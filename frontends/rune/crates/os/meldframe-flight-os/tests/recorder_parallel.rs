//! Several processes start the recorder in one directory at the same moment, as several instances of the app do: none of
//! them loses its recorder, and the retention rule of one never deletes the run of another that is still going.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use meldframe_flight::limits::MAX_RUNS;
use meldframe_flight::{RunId, Store};
use meldframe_flight_os::DirStore;

const PROBE: &str = env!("CARGO_BIN_EXE_meldframe-flight-probe");

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "meldframe-parallel-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        Tmp(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `n` ended runs that are old enough to be deleted by the retention rule.
fn old_runs(root: &PathBuf, n: u64) {
    let mut store = DirStore::new(root).expect("store");
    for i in 1..=n {
        let run = RunId::from_start(i);
        store.create_run(&run).expect("create");
        store.write(&run, "meta.json", b"{}").expect("write");
        store.write(&run, "end.json", b"{}").expect("write");
    }
}

fn start_all(root: &PathBuf, n: usize, hold_ms: &str) -> Vec<std::process::Output> {
    let children: Vec<_> = (0..n)
        .map(|_| {
            Command::new(PROBE)
                .arg(root)
                .arg("recorder")
                .arg(hold_ms)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn")
        })
        .collect();
    children
        .into_iter()
        .map(|c| c.wait_with_output().expect("wait"))
        .collect()
}

#[test]
fn many_processes_that_start_together_all_get_a_recorder() {
    for round in 0..4 {
        let tmp = Tmp::new();
        old_runs(&tmp.0.join("flight"), MAX_RUNS as u64 + 2);
        let outs = start_all(&tmp.0.join("flight"), 16, "0");
        for (i, out) in outs.iter().enumerate() {
            assert_eq!(
                out.status.code(),
                Some(0),
                "round {round}, process {i}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        // Runs that ended may be deleted by a later start and their names taken again; only live runs are unique (below).
    }
}

#[test]
fn a_run_that_is_still_going_is_not_deleted_by_the_retention_of_another_process() {
    let tmp = Tmp::new();
    old_runs(&tmp.0.join("flight"), MAX_RUNS as u64 + 2);
    // Each process holds its run open for 300 ms after it starts and then writes to it and ends it: a retention that deleted a
    // live run would make that write fail.
    let outs = start_all(&tmp.0.join("flight"), 24, "300");
    for (i, out) in outs.iter().enumerate() {
        assert_eq!(
            out.status.code(),
            Some(0),
            "process {i}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mut names: Vec<String> = outs
        .iter()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(
        names.len(),
        24,
        "processes that were live together had a run of their own each: {names:?}"
    );
    let mut names: Vec<String> = outs
        .iter()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(
        names.len(),
        24,
        "processes that were live together had a run of their own each: {names:?}"
    );
    let store = DirStore::new(tmp.0.join("flight")).expect("store");
    let ended = store
        .runs()
        .expect("runs")
        .into_iter()
        .filter(|r| {
            store
                .files(&r.id)
                .is_ok_and(|f| f.iter().any(|i| i.name == "end.json"))
        })
        .count();
    assert!(
        ended >= 24,
        "all 24 live runs ended and kept their files: {ended}"
    );
}

#[test]
fn forty_processes_live_together_under_the_cap_all_keep_their_runs() {
    let tmp = Tmp::new();
    old_runs(&tmp.0.join("flight"), MAX_RUNS as u64 + 2);
    let outs = start_all(&tmp.0.join("flight"), 40, "300");
    for (i, out) in outs.iter().enumerate() {
        assert_eq!(
            out.status.code(),
            Some(0),
            "process {i}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mut names: Vec<String> = outs
        .iter()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 40, "{names:?}");
}
