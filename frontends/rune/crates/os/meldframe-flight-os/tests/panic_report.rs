//! `report_panic`: what the hook does with the flight lock, without a process-wide hook (the hook itself is run in a
//! child process by `panic_hook.rs`).

use std::sync::{Arc, Mutex};

use meldframe_flight::report::{Payload, PayloadClass};
use meldframe_flight::{
    BuildInfo, FileInfo, Flight, Location, MemStore, ReportKind, RunId, RunInfo, Scrubber, Store,
    StoreError,
};
use meldframe_flight_os::{Outcome, report_panic};

fn flight() -> Arc<Mutex<Flight<MemStore>>> {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let f = Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start");
    Arc::new(Mutex::new(f))
}

fn kind(text: &str) -> ReportKind {
    ReportKind::Panic {
        payload: Payload::hidden(PayloadClass::String, text),
        location: Some(Location {
            file: "crates/core/meldframe-flight/src/lib.rs".into(),
            line: 3,
            column: 4,
        }),
        thread: Some("main".into()),
    }
}

fn reports(f: &Arc<Mutex<Flight<MemStore>>>) -> Vec<String> {
    let g = f.lock().expect("lock");
    g.store()
        .files(g.run())
        .expect("files")
        .into_iter()
        .map(|i| i.name)
        .filter(|n| n.starts_with("report-"))
        .collect()
}

#[test]
fn a_free_lock_gives_a_report_that_hides_the_message() {
    let f = flight();
    assert_eq!(
        report_panic(&f, 7, &kind("Q3 revenue plan is missing")),
        Outcome::Written
    );
    assert_eq!(reports(&f), ["report-01.json"]);
    let g = f.lock().expect("lock");
    let text =
        String::from_utf8(g.store().read(g.run(), "report-01.json").expect("read")).expect("utf8");
    assert!(
        text.contains("\"kind\":\"panic\"") && text.contains("\"tick\":7"),
        "{text}"
    );
    assert!(!text.contains("Q3") && !text.contains("revenue"), "{text}");
}

#[test]
fn a_lock_the_panicking_thread_holds_is_not_waited_for() {
    let f = flight();
    let guard = f.lock().expect("lock");
    // The same thread holds the lock, as when a panic starts inside a call on the flight: a `lock()` here would
    // deadlock, and `report_panic` must answer at once.
    assert_eq!(report_panic(&f, 1, &kind("boom")), Outcome::Busy);
    drop(guard);
    assert!(reports(&f).is_empty(), "no report was written");
    assert_eq!(
        report_panic(&f, 2, &kind("boom")),
        Outcome::Written,
        "the next one finds the lock free"
    );
}

#[test]
fn a_lock_another_thread_holds_is_not_waited_for() {
    let f = flight();
    let (held, release) = std::sync::mpsc::channel::<()>();
    let (ready, wait) = std::sync::mpsc::channel::<()>();
    let other = Arc::clone(&f);
    let t = std::thread::spawn(move || {
        let _guard = other.lock().expect("lock");
        ready.send(()).expect("ready");
        release.recv().expect("release");
    });
    wait.recv().expect("wait");
    assert_eq!(report_panic(&f, 1, &kind("boom")), Outcome::Busy);
    held.send(()).expect("send");
    t.join().expect("join");
}

#[test]
fn a_lock_poisoned_by_an_earlier_panic_is_still_used() {
    let f = flight();
    let again = Arc::clone(&f);
    let _ = std::thread::spawn(move || {
        let _guard = again.lock().expect("lock");
        panic!("poisons the lock");
    })
    .join();
    assert!(f.is_poisoned());
    assert_eq!(report_panic(&f, 1, &kind("boom")), Outcome::Written);
    let g = f.lock().unwrap_or_else(|p| p.into_inner());
    assert_eq!(
        g.store()
            .files(g.run())
            .expect("files")
            .iter()
            .filter(|i| i.name.starts_with("report-"))
            .count(),
        1
    );
}

#[test]
fn a_panic_after_the_eight_reports_takes_the_last_slot_and_a_store_that_fails_is_failed() {
    let f = flight();
    for n in 0..8 {
        assert_eq!(report_panic(&f, n, &kind("boom")), Outcome::Written);
    }
    // The panics that were caught used the eight; the one that ends the program is not the one without a report.
    assert_eq!(report_panic(&f, 9, &kind("boom")), Outcome::Written);
    assert_eq!(report_panic(&f, 10, &kind("boom")), Outcome::Written);
    assert_eq!(reports(&f).len(), 8, "no ninth file");
    {
        let g = f.lock().expect("lock");
        let text = String::from_utf8(g.store().read(g.run(), "report-08.json").expect("read"))
            .expect("utf8");
        assert!(
            text.contains("\"tick\":10"),
            "the newest panic is in the last slot: {text}"
        );
        let text = String::from_utf8(g.store().read(g.run(), "report-07.json").expect("read"))
            .expect("utf8");
        assert!(
            text.contains("\"tick\":6"),
            "the others are untouched: {text}"
        );
    }
    // Only a panic takes the last slot; another kind past the eight is capped.
    assert_eq!(
        report_panic(&f, 11, &ReportKind::Signal { number: 6 }),
        Outcome::Capped
    );

    struct Broken(MemStore);
    impl Store for Broken {
        fn runs(&self) -> Result<Vec<RunInfo>, StoreError> {
            self.0.runs()
        }
        fn create_run(&mut self, run: &RunId) -> Result<(), StoreError> {
            self.0.create_run(run)
        }
        fn write(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
            if name.starts_with("report-") {
                return Err(StoreError("write failed: no space".into()));
            }
            self.0.write(run, name, data)
        }
        fn append(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
            self.0.append(run, name, data)
        }
        fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, StoreError> {
            self.0.read(run, name)
        }
        fn files(&self, run: &RunId) -> Result<Vec<FileInfo>, StoreError> {
            self.0.files(run)
        }
        fn delete_run(&mut self, run: &RunId) -> Result<(), StoreError> {
            self.0.delete_run(run)
        }
    }
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let flight = Flight::start(
        Broken(MemStore::new()),
        RunId::from_start(1),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start");
    let broken = Arc::new(Mutex::new(flight));
    assert_eq!(report_panic(&broken, 1, &kind("boom")), Outcome::Failed);
}
