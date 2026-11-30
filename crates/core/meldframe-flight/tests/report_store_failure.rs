//! A crash report survives a store that fails: a log that cannot be appended to does not stop the report, and a report
//! that could not be written does not use up one of the slots of the run.

use std::cell::Cell;
use std::rc::Rc;

use meldframe_flight::limits::MAX_REPORTS;
use meldframe_flight::{
    BuildInfo, Event, FileInfo, Flight, Kind, MemStore, ReportKind, RunId, RunInfo, Scrubber,
    Store, StoreError, Value,
};
use serde_json::Value as Json;

/// A store in memory whose `append` and `write` can be made to fail from the outside, once the run has started.
struct Flaky {
    inner: MemStore,
    append_fails: Rc<Cell<bool>>,
    write_fails: Rc<Cell<bool>>,
}

fn refused() -> StoreError {
    StoreError("write failed: no space left".into())
}

impl Store for Flaky {
    fn runs(&self) -> Result<Vec<RunInfo>, StoreError> {
        self.inner.runs()
    }
    fn create_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        self.inner.create_run(run)
    }
    fn write(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        if self.write_fails.get() {
            return Err(refused());
        }
        self.inner.write(run, name, data)
    }
    fn append(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        if self.append_fails.get() {
            return Err(refused());
        }
        self.inner.append(run, name, data)
    }
    fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, StoreError> {
        self.inner.read(run, name)
    }
    fn files(&self, run: &RunId) -> Result<Vec<FileInfo>, StoreError> {
        self.inner.files(run)
    }
    fn delete_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        self.inner.delete_run(run)
    }
}

type Switch = Rc<Cell<bool>>;

fn started() -> (Flight<Flaky>, Switch, Switch) {
    let (append_fails, write_fails) = (Switch::default(), Switch::default());
    let store = Flaky {
        inner: MemStore::new(),
        append_fails: append_fails.clone(),
        write_fails: write_fails.clone(),
    };
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "aarch64-macos");
    let f = Flight::start(store, RunId::from_start(1), build, Scrubber::new(), 0).expect("start");
    (f, append_fails, write_fails)
}

fn read(f: &Flight<Flaky>, name: &str) -> Json {
    serde_json::from_slice(&f.store().read(f.run(), name).expect("read")).expect("json")
}

#[test]
fn a_log_that_cannot_be_appended_to_does_not_stop_the_report() {
    let (mut f, append_fails, _) = started();
    f.event(Event::new(1, Kind::Action).with("action", Value::Code("nudge")))
        .expect("event");
    append_fails.set(true);
    assert!(
        f.event(Event::new(2, Kind::Notice)).is_err(),
        "the log is broken"
    );
    let name = f
        .report(50, &ReportKind::Signal { number: 11 })
        .expect("a report is written although the log is not")
        .expect("a slot is free");
    assert_eq!(name, "report-01.json");
    let v = read(&f, &name);
    assert_eq!(v["detail"]["number"], 11);
    let kinds: Vec<&str> = v["recent"]
        .as_array()
        .expect("recent")
        .iter()
        .map(|e| e["kind"].as_str().expect("kind"))
        .collect();
    assert_eq!(
        kinds,
        ["start", "action", "notice", "signal"],
        "the ring holds the entries the log could not take, the report's own event among them"
    );
}

#[test]
fn a_report_that_cannot_be_written_does_not_use_up_a_slot() {
    let (mut f, _, write_fails) = started();
    write_fails.set(true);
    for n in 0..(MAX_REPORTS + 3) {
        assert!(
            f.report(n as u64, &ReportKind::Signal { number: 6 })
                .is_err(),
            "attempt {n}"
        );
    }
    write_fails.set(false);
    for n in 1..=MAX_REPORTS {
        let name = f
            .report(100, &ReportKind::Signal { number: 6 })
            .expect("report")
            .expect("every slot is still free");
        assert_eq!(name, format!("report-{n:02}.json"));
    }
    assert_eq!(
        f.report(100, &ReportKind::Signal { number: 6 })
            .expect("report"),
        None
    );
    f.finish(200).expect("finish");
    assert_eq!(read(&f, "end.json")["reports"], MAX_REPORTS);
}
