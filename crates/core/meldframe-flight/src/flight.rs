//! The recorder of one run, over a [`Store`]: events and samples into a ring and a capped log, and reports on request.

use serde_json::{Value as Json, json};

use crate::limits::{
    MAX_LINE, MAX_LOG_BYTES, MAX_LOG_LINES, MAX_META_BYTES, MAX_REPORT_BYTES, MAX_REPORTS,
    REPORT_RECENT, RING_BYTES, RING_ENTRIES,
};
use crate::record::{BuildInfo, Event, Kind, Sample, Value};
use crate::report::ReportKind;
use crate::ring::Ring;
use crate::scrub::Scrubber;
use crate::store::{RunId, Store, StoreError, plan_retention_except};

/// The log of a run: one JSON object a line, events and samples.
pub const LOG_FILE: &str = "events.jsonl";
/// What a run is: written when it starts.
pub const META_FILE: &str = "meta.json";
/// Written when a run stops on purpose; a run without it ended some other way.
pub const END_FILE: &str = "end.json";
/// The schema number of every record; a reader that does not know it leaves the file alone.
pub const SCHEMA: u32 = 1;

/// The name of the n-th report of a run (counting from 1).
pub fn report_file(n: usize) -> String {
    format!("report-{n:02}.json")
}

/// The flight recorder of one run. Time is a tick the caller passes to every call; nothing here reads a clock.
#[derive(Debug)]
pub struct Flight<S: Store> {
    store: S,
    run: RunId,
    build: BuildInfo,
    scrubber: Scrubber,
    ring: Ring<Json>,
    log_bytes: usize,
    log_lines: usize,
    dropped: u64,
    stuck: usize,
    reports: usize,
}

impl<S: Store> Flight<S> {
    /// Starts `run`: deletes the oldest runs the retention rule asks for ([`plan_retention_except`]), creates the run
    /// and writes its meta record. A run that cannot be deleted stays, in the count and in the bytes, and the next
    /// oldest is deleted in its place; how many stayed is [`Flight::stuck_runs`] and a notice event says so.
    pub fn start(
        mut store: S,
        run: RunId,
        build: BuildInfo,
        scrubber: Scrubber,
        tick: u64,
    ) -> Result<Self, StoreError> {
        let mut runs = store.runs()?;
        let mut stuck: Vec<RunId> = Vec::new();
        while let Some(old) = plan_retention_except(&runs, &stuck).into_iter().next() {
            match store.delete_run(&old) {
                Ok(()) => runs.retain(|r| r.id != old),
                Err(_) => stuck.push(old),
            }
        }
        store.create_run(&run)?;
        let meta = json!({"schema": SCHEMA, "run": run.as_str(), "build": build.json(), "startTick": tick});
        store.write(&run, META_FILE, bounded(&meta, MAX_META_BYTES).as_bytes())?;
        let mut flight = Flight {
            store,
            run,
            build,
            scrubber,
            ring: Ring::new(RING_ENTRIES, RING_BYTES),
            log_bytes: 0,
            log_lines: 0,
            dropped: 0,
            stuck: stuck.len(),
            reports: 0,
        };
        flight.event(Event::new(tick, Kind::Start))?;
        if flight.stuck > 0 {
            let stuck = flight.stuck as u64;
            flight.event(
                Event::new(tick, Kind::Notice).with("retention_stuck", Value::Count(stuck)),
            )?;
        }
        Ok(flight)
    }

    pub fn run(&self) -> &RunId {
        &self.run
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// How many old runs the retention rule wanted deleted and the store could not delete.
    pub fn stuck_runs(&self) -> usize {
        self.stuck
    }

    /// Lines that were not written to the log because a cap was reached (the ring still held them).
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Records an event: every field is made safe and scrubbed first.
    pub fn event(&mut self, event: Event) -> Result<(), StoreError> {
        let json = event.kept(&self.scrubber).json();
        self.line(json)
    }

    /// Records a performance sample.
    pub fn sample(&mut self, sample: Sample) -> Result<(), StoreError> {
        self.line(sample.json())
    }

    fn line(&mut self, json: Json) -> Result<(), StoreError> {
        let mut line = json.to_string();
        if line.len() >= MAX_LINE {
            self.dropped += 1;
            return Ok(());
        }
        line.push('\n');
        self.ring.push(line.len(), json);
        if self.log_lines >= MAX_LOG_LINES || self.log_bytes + line.len() > MAX_LOG_BYTES {
            self.dropped += 1;
            return Ok(());
        }
        self.store.append(&self.run, LOG_FILE, line.as_bytes())?;
        self.log_lines += 1;
        self.log_bytes += line.len();
        Ok(())
    }

    /// Writes a report and records its event. Returns the file name, or `None` when the run has written
    /// [`MAX_REPORTS`] already.
    pub fn report(&mut self, tick: u64, kind: &ReportKind) -> Result<Option<String>, StoreError> {
        self.event(Event::new(tick, kind.event_kind()))?;
        if self.reports >= MAX_REPORTS {
            return Ok(None);
        }
        let detail = kind.detail(&self.scrubber);
        let mut recent = REPORT_RECENT;
        let text = loop {
            let body = json!({
                "schema": SCHEMA,
                "kind": kind.name(),
                "run": self.run.as_str(),
                "tick": tick,
                "build": self.build.json(),
                "detail": detail,
                "recent": self.ring.newest(recent).collect::<Vec<_>>(),
            })
            .to_string();
            if body.len() <= MAX_REPORT_BYTES || recent == 0 {
                break body;
            }
            recent /= 2;
        };
        self.reports += 1;
        let name = report_file(self.reports);
        self.store.write(&self.run, &name, text.as_bytes())?;
        Ok(Some(name))
    }

    /// Stops the run on purpose: a stop event and the end record.
    pub fn finish(&mut self, tick: u64) -> Result<(), StoreError> {
        self.event(Event::new(tick, Kind::Stop))?;
        let end = json!({"schema": SCHEMA, "tick": tick, "lines": self.log_lines, "dropped": self.dropped, "reports": self.reports});
        self.store.write(
            &self.run,
            END_FILE,
            bounded(&end, MAX_META_BYTES).as_bytes(),
        )
    }
}

/// `json` as text, or `{}` when it would pass `max` bytes (the records that use this hold numbers and short names).
fn bounded(json: &Json, max: usize) -> String {
    let text = json.to_string();
    if text.len() <= max {
        text
    } else {
        "{}".to_owned()
    }
}
