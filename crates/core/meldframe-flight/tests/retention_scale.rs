//! The retention rule at the size a crash loop gives it: a store that refuses every deletion (every run looks live) must not
//! make a start slower with each run, and must not be asked about a run twice.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use meldframe_flight::limits::MAX_RUNS;
use meldframe_flight::{
    BuildInfo, FileInfo, Flight, MemStore, RunId, RunInfo, Scrubber, Store, StoreError,
    plan_retention, plan_retention_except,
};

/// A store in memory that refuses to delete some runs and counts the deletions it was asked for.
struct Refusing {
    inner: MemStore,
    refuse_all: bool,
    asked: Rc<Cell<usize>>,
    seen: Rc<std::cell::RefCell<BTreeSet<RunId>>>,
    asked_twice: Rc<Cell<bool>>,
}

impl Store for Refusing {
    fn runs(&self) -> Result<Vec<RunInfo>, StoreError> {
        self.inner.runs()
    }
    fn create_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        self.inner.create_run(run)
    }
    fn write(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        self.inner.write(run, name, data)
    }
    fn append(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        self.inner.append(run, name, data)
    }
    fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, StoreError> {
        self.inner.read(run, name)
    }
    fn files(&self, run: &RunId) -> Result<Vec<FileInfo>, StoreError> {
        self.inner.files(run)
    }
    fn delete_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        self.asked.set(self.asked.get() + 1);
        if !self.seen.borrow_mut().insert(run.clone()) {
            self.asked_twice.set(true);
        }
        if self.refuse_all {
            return Err(StoreError("run looks live".into()));
        }
        self.inner.delete_run(run)
    }
}

fn build() -> BuildInfo {
    BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux")
}

fn many_runs(n: u64) -> MemStore {
    let mut s = MemStore::new();
    for i in 1..=n {
        s.create_run(&RunId::from_start(i)).expect("create");
    }
    s
}

#[test]
fn a_store_that_refuses_every_deletion_is_asked_once_for_each_run_and_a_start_is_fast() {
    let n = 3_000;
    let asked = Rc::new(Cell::new(0));
    let twice = Rc::new(Cell::new(false));
    let store = Refusing {
        inner: many_runs(n),
        refuse_all: true,
        asked: Rc::clone(&asked),
        seen: Rc::default(),
        asked_twice: Rc::clone(&twice),
    };
    let start = Instant::now();
    let flight =
        Flight::start(store, RunId::from_start(n + 1), build(), Scrubber::new(), 0).expect("start");
    let took = start.elapsed();
    assert_eq!(
        asked.get(),
        n as usize,
        "each run was asked about once and no more"
    );
    assert!(!twice.get());
    assert_eq!(
        flight.stuck_runs(),
        n as usize,
        "every run stayed, and the start says how many"
    );
    // The old loop took about 20 seconds for 2,000 runs; this is a generous bound, the count above is the real check.
    assert!(took < Duration::from_secs(10), "{took:?}");
}

#[test]
fn a_store_that_refuses_some_deletions_still_gets_the_rule_applied_to_the_rest() {
    let n = 40;
    let store = Refusing {
        inner: many_runs(n),
        refuse_all: false,
        asked: Rc::default(),
        seen: Rc::default(),
        asked_twice: Rc::default(),
    };
    let flight =
        Flight::start(store, RunId::from_start(n + 1), build(), Scrubber::new(), 0).expect("start");
    let left = flight.store().runs().expect("runs").len();
    assert_eq!(
        left, MAX_RUNS,
        "the rule leaves the newest runs and the new one"
    );
    assert_eq!(flight.stuck_runs(), 0);
}

#[test]
fn the_plan_is_the_same_with_a_long_list_of_stuck_runs() {
    let runs: Vec<RunInfo> = (1..=5_000)
        .map(|i| RunInfo {
            id: RunId::from_start(i),
            bytes: 0,
        })
        .collect();
    let stuck: Vec<RunId> = (1..=4_000).map(RunId::from_start).collect();
    let start = Instant::now();
    let plan = plan_retention_except(&runs, &stuck);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(
        plan.first(),
        Some(&RunId::from_start(4_001)),
        "the oldest run that is not stuck"
    );
    assert_eq!(
        plan.len(),
        1_000,
        "all the runs that are not stuck, since the stuck ones alone are over the cap"
    );
    assert_eq!(plan_retention(&runs).first(), Some(&RunId::from_start(1)));
}

#[test]
fn the_bytes_of_a_deleted_run_leave_the_total_so_that_only_as_many_runs_go_as_the_cap_needs() {
    use meldframe_flight::limits::MAX_TOTAL_BYTES;
    let mut s = MemStore::new();
    // Three runs of 5.2 MiB: with the room for a new run they pass the 16 MiB; with the oldest gone they do not.
    let size = MAX_TOTAL_BYTES * 52 / 160;
    for i in 1..=3 {
        let run = RunId::from_start(i);
        s.create_run(&run).expect("create");
        s.write(&run, "big.json", &vec![b'x'; size]).expect("write");
    }
    let flight =
        Flight::start(s, RunId::from_start(4), build(), Scrubber::new(), 0).expect("start");
    let mut ids: Vec<String> = flight
        .store()
        .runs()
        .expect("runs")
        .into_iter()
        .map(|r| r.id.as_str().to_owned())
        .collect();
    ids.sort();
    assert_eq!(
        ids,
        [
            RunId::from_start(2).as_str(),
            RunId::from_start(3).as_str(),
            RunId::from_start(4).as_str()
        ],
        "only the oldest went"
    );
}
