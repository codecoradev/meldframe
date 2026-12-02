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
use crate::store::{RunId, Store, StoreError, over_retention};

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

/// What the ring holds of one line: the line as the log has it, and, for an event with free text, the same event with
/// the text replaced by its length (a report takes that one unless a build for developers asked for the text).
#[derive(Debug)]
struct Entry {
    full: Json,
    without_text: Option<Json>,
}

/// The flight recorder of one run. Time is a tick the caller passes to every call; nothing here reads a clock.
#[derive(Debug)]
pub struct Flight<S: Store> {
    store: S,
    run: RunId,
    build: BuildInfo,
    scrubber: Scrubber,
    ring: Ring<Entry>,
    log_bytes: usize,
    log_lines: usize,
    dropped: u64,
    stuck: usize,
    reports: usize,
}

impl<S: Store> Flight<S> {
    /// Starts `run`: deletes the oldest runs the retention rule asks for ([`crate::plan_retention_except`]), creates the run
    /// and writes its meta record. A run that cannot be deleted stays, in the count and in the bytes, and the next
    /// oldest is deleted in its place; how many stayed is [`Flight::stuck_runs`] and a notice event says so.
    pub fn start(
        mut store: S,
        run: RunId,
        build: BuildInfo,
        scrubber: Scrubber,
        tick: u64,
    ) -> Result<Self, StoreError> {
        // One pass over the runs, oldest first: each is asked about once. What cannot be deleted stays, in the count and in
        // the bytes, and the next oldest is asked in its place, which is what `plan_retention_except` plans; this does it
        // without making the plan again after each answer, which took time with the cube of the runs that stayed.
        let mut runs = store.runs()?;
        runs.sort_by(|a, b| a.id.cmp(&b.id));
        let mut total: u64 = runs.iter().map(|r| r.bytes).sum();
        let mut left = runs.len();
        let mut stuck = 0;
        for old in &runs {
            if !over_retention(left, total) {
                break;
            }
            match store.delete_run(&old.id) {
                Ok(()) => {
                    total -= old.bytes;
                    left -= 1;
                }
                Err(_) => stuck += 1,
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
            stuck,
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
        let kept = event.kept(&self.scrubber);
        self.line(kept.json(), kept.json_without_text())
    }

    /// Records a performance sample.
    pub fn sample(&mut self, sample: Sample) -> Result<(), StoreError> {
        self.line(sample.json(), None)
    }

    fn line(&mut self, json: Json, without_text: Option<Json>) -> Result<(), StoreError> {
        let mut line = json.to_string();
        if line.len() >= MAX_LINE {
            self.dropped += 1;
            return Ok(());
        }
        line.push('\n');
        let entry = Entry {
            full: json,
            without_text,
        };
        self.ring.push(line.len(), entry);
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
    ///
    /// A log that cannot be appended to does not stop the report (the event is in the ring, and so in the report). An
    /// error is a report that could not be written, and it uses up no slot; a caller that tries again logs the
    /// report's own event once more, so the log and the ring hold it once for each try. The newest entries it
    /// carries have their free text replaced by its length, unless the kind is a panic whose payload keeps its first
    /// line ([`crate::report::Payload::with_first_line`]).
    ///
    /// This is not async-signal-safe: it formats text, builds JSON, allocates, does file I/O and needs `&mut self`.
    /// A signal handler must not call it (see [`ReportKind::Signal`]). A panic hook may, but it runs on the thread
    /// that panicked, which may hold any lock of the program: the hook must not wait for a lock around this `Flight`
    /// that the panicking thread may already hold, or the program hangs where it should have left a report. Take
    /// such a lock with `try_lock` and leave without a report when it is not free.
    pub fn report(&mut self, tick: u64, kind: &ReportKind) -> Result<Option<String>, StoreError> {
        self.write_report(tick, kind, false)
    }

    /// As [`Flight::report`], except that when the run has written [`MAX_REPORTS`] already the report goes into the last
    /// slot and replaces what was there, so the newest is never the one that has none. For a panic: a program that
    /// catches panics can use up the eight, and the panic that ends it comes after them. What was in the last slot is lost
    /// whatever kind it was: a panic after eight reports can replace a lost GPU's report, and a later one replaces that panic's.
    pub fn report_latest(
        &mut self,
        tick: u64,
        kind: &ReportKind,
    ) -> Result<Option<String>, StoreError> {
        self.write_report(tick, kind, true)
    }

    fn write_report(
        &mut self,
        tick: u64,
        kind: &ReportKind,
        replace_last: bool,
    ) -> Result<Option<String>, StoreError> {
        // The log may be what is broken (a full disk, a lost permission), and the report is what must survive: the
        // event is in the ring either way, so the report has it, and a failure to log it is not the caller's to handle.
        let _ = self.event(Event::new(tick, kind.event_kind()));
        if self.reports >= MAX_REPORTS && !replace_last {
            return Ok(None);
        }
        let slot = (self.reports + 1).min(MAX_REPORTS);
        let detail = kind.detail(&self.scrubber);
        let keep_text = kind.keeps_text();
        let mut recent = REPORT_RECENT;
        let text = loop {
            let body = json!({
                "schema": SCHEMA,
                "kind": kind.name(),
                "run": self.run.as_str(),
                "tick": tick,
                "build": self.build.json(),
                "detail": detail,
                "recent": self
                    .ring
                    .newest(recent)
                    .map(|e| match &e.without_text {
                        Some(hidden) if !keep_text => hidden,
                        _ => &e.full,
                    })
                    .collect::<Vec<_>>(),
            })
            .to_string();
            if body.len() <= MAX_REPORT_BYTES || recent == 0 {
                break body;
            }
            recent /= 2;
        };
        let name = report_file(slot);
        self.store.write(&self.run, &name, text.as_bytes())?;
        // Only a report that was written takes a slot, so a store that fails does not use up the run's eight.
        self.reports = slot;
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
