//! `DirStore` against a real directory: the contract of `Store`, the safety of names and links, and a whole run.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use meldframe_flight::limits::{MAX_BUNDLE_FILE, MAX_RUNS};
use meldframe_flight::{BuildInfo, Event, Flight, Kind, ReportKind, RunId, Scrubber, Store, Value};
use meldframe_flight_os::DirStore;

/// A directory of its own under the system's temporary one, removed when it goes out of scope.
struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "meldframe-flight-os-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        Tmp(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn store(tmp: &Tmp) -> DirStore {
    DirStore::new(tmp.path().join("flight")).expect("store")
}

fn run(n: u64) -> RunId {
    RunId::from_start(n)
}

#[test]
fn a_store_creates_its_root_and_a_run_once() {
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    assert!(s.runs().expect("runs").is_empty());
    s.create_run(&run(1)).expect("create");
    assert_eq!(s.create_run(&run(1)).expect_err("twice").0, "run exists");
    assert_eq!(s.runs().expect("runs").len(), 1);
}

#[test]
fn write_replaces_and_append_adds_and_read_gives_the_whole_file() {
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    s.create_run(&run(1)).expect("create");
    s.append(&run(1), "events.jsonl", b"a\n").expect("append");
    s.append(&run(1), "events.jsonl", b"b\n").expect("append");
    assert_eq!(s.read(&run(1), "events.jsonl").expect("read"), b"a\nb\n");
    s.write(&run(1), "meta.json", b"{\"x\":1}").expect("write");
    s.write(&run(1), "meta.json", b"{}").expect("write again");
    assert_eq!(s.read(&run(1), "meta.json").expect("read"), b"{}");
    let files = s.files(&run(1)).expect("files");
    let listed: Vec<(&str, u64)> = files.iter().map(|f| (f.name.as_str(), f.bytes)).collect();
    assert_eq!(listed, [("events.jsonl", 4), ("meta.json", 2)]);
    let runs = s.runs().expect("runs");
    assert_eq!((runs[0].id.clone(), runs[0].bytes), (run(1), 6));
}

#[test]
fn a_missing_run_or_file_is_an_error_that_names_no_path() {
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    for err in [
        s.write(&run(9), "a.json", b"x").expect_err("no run"),
        s.append(&run(9), "a.json", b"x").expect_err("no run"),
        s.read(&run(9), "a.json").expect_err("no run"),
        s.files(&run(9)).expect_err("no run"),
        s.delete_run(&run(9)).expect_err("no run"),
    ] {
        let text = err.to_string();
        assert!(!text.contains("meldframe") && !text.contains('/'), "{text}");
    }
    s.create_run(&run(1)).expect("create");
    let err = s.read(&run(1), "nothing.json").expect_err("no file");
    assert!(err.to_string().starts_with("read the file failed"), "{err}");
}

#[test]
fn a_name_that_could_leave_the_run_is_refused_before_the_disk() {
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    s.create_run(&run(1)).expect("create");
    for name in [
        "../escape",
        "a/b",
        "a\\b",
        "..",
        ".hidden",
        "UPPER",
        "",
        "a.b.c",
        "x y",
    ] {
        assert!(s.write(&run(1), name, b"x").is_err(), "{name:?}");
        assert!(s.append(&run(1), name, b"x").is_err(), "{name:?}");
        assert!(s.read(&run(1), name).is_err(), "{name:?}");
    }
    assert!(!tmp.path().join("escape").exists());
    assert!(!tmp.path().join("flight").join("escape").exists());
    assert!(s.files(&run(1)).expect("files").is_empty());
}

#[test]
fn things_this_crate_did_not_write_are_not_runs_or_files() {
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    let root = tmp.path().join("flight");
    fs::write(root.join("notes.txt"), "x").expect("file");
    fs::create_dir(root.join("run-short")).expect("dir");
    fs::create_dir(root.join(format!("{}x", run(1).as_str()))).expect("dir");
    fs::write(root.join(run(2).as_str()), "a file named like a run").expect("file");
    s.create_run(&run(3)).expect("create");
    fs::write(root.join(run(3).as_str()).join("Not Valid.txt"), "x").expect("file");
    fs::create_dir(root.join(run(3).as_str()).join("sub")).expect("dir");
    s.write(&run(3), "ok.json", b"1").expect("write");
    let ids: Vec<RunId> = s.runs().expect("runs").into_iter().map(|r| r.id).collect();
    assert_eq!(ids, [run(3)]);
    let names: Vec<String> = s
        .files(&run(3))
        .expect("files")
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names, ["ok.json"]);
    assert!(
        s.read(&run(2), "ok.json").is_err(),
        "a file named like a run is not a run"
    );
}

#[cfg(unix)]
#[test]
fn a_link_is_never_followed() {
    use std::os::unix::fs::symlink;
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    let root = tmp.path().join("flight");
    let outside = tmp.path().join("outside.txt");
    fs::write(&outside, "keep").expect("outside");
    s.create_run(&run(1)).expect("create");
    let dir = root.join(run(1).as_str());
    symlink(&outside, dir.join("events.jsonl")).expect("link");
    assert!(
        s.append(&run(1), "events.jsonl", b"x").is_err(),
        "an append through a link"
    );
    assert!(
        s.read(&run(1), "events.jsonl").is_err(),
        "a read through a link"
    );
    assert!(
        s.files(&run(1)).expect("files").is_empty(),
        "a link is not a file"
    );
    symlink(&outside, dir.join("meta.json")).expect("link");
    s.write(&run(1), "meta.json", b"mine")
        .expect("a write replaces the link");
    assert_eq!(fs::read_to_string(&outside).expect("outside"), "keep");
    assert_eq!(s.read(&run(1), "meta.json").expect("read"), b"mine");
    // A run that is a link to a directory elsewhere is not a run, and deleting it leaves the target alone.
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("dir");
    fs::write(elsewhere.join("a.json"), "x").expect("file");
    symlink(&elsewhere, root.join(run(2).as_str())).expect("link");
    assert!(s.runs().expect("runs").iter().all(|r| r.id != run(2)));
    assert!(s.read(&run(2), "a.json").is_err());
    assert!(s.delete_run(&run(2)).is_err());
    assert!(elsewhere.join("a.json").exists());
}

#[cfg(unix)]
#[test]
fn a_link_planted_at_the_temporary_name_of_a_write_is_replaced_and_not_followed() {
    use std::os::unix::fs::symlink;
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    s.create_run(&run(1)).expect("create");
    let dir = tmp.path().join("flight").join(run(1).as_str());
    let outside = tmp.path().join("outside.txt");
    fs::write(&outside, "keep").expect("outside");
    symlink(&outside, dir.join("meta.json.part")).expect("link");
    s.write(&run(1), "meta.json", b"mine")
        .expect("the write goes on");
    assert_eq!(
        fs::read_to_string(&outside).expect("outside"),
        "keep",
        "nothing was written through the link"
    );
    assert_eq!(s.read(&run(1), "meta.json").expect("read"), b"mine");
    // A stale half file of a write that was cut short is replaced, whatever it held.
    fs::write(dir.join("meta.json.part"), "stale half").expect("stale");
    s.write(&run(1), "meta.json", b"again").expect("write");
    assert_eq!(s.read(&run(1), "meta.json").expect("read"), b"again");
    let names: Vec<String> = fs::read_dir(&dir)
        .expect("dir")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["meta.json"], "no part file is left");
}

#[cfg(unix)]
#[test]
fn directories_are_private_to_the_person_and_so_are_files() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    s.create_run(&run(1)).expect("create");
    s.append(&run(1), "events.jsonl", b"x").expect("append");
    s.write(&run(1), "meta.json", b"x").expect("write");
    let mode = |p: PathBuf| fs::metadata(p).expect("meta").permissions().mode() & 0o777;
    let root = tmp.path().join("flight");
    assert_eq!(mode(root.clone()), 0o700);
    assert_eq!(mode(root.join(run(1).as_str())), 0o700);
    assert_eq!(mode(root.join(run(1).as_str()).join("events.jsonl")), 0o600);
    assert_eq!(mode(root.join(run(1).as_str()).join("meta.json")), 0o600);
}

#[test]
fn a_write_leaves_no_part_file_and_a_file_over_the_cap_is_not_read() {
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    s.create_run(&run(1)).expect("create");
    s.write(&run(1), "report-01.json", b"{}").expect("write");
    let dir = tmp.path().join("flight").join(run(1).as_str());
    let all: Vec<String> = fs::read_dir(&dir)
        .expect("dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(all, ["report-01.json"]);
    s.write(&run(1), "big.json", &vec![b'x'; MAX_BUNDLE_FILE])
        .expect("at the cap");
    assert_eq!(
        s.read(&run(1), "big.json").expect("read").len(),
        MAX_BUNDLE_FILE
    );
    s.write(&run(1), "bigger.json", &vec![b'x'; MAX_BUNDLE_FILE + 1])
        .expect("write");
    assert_eq!(
        s.read(&run(1), "bigger.json").expect_err("too large").0,
        "file is too large"
    );
}

#[test]
fn deleting_a_run_removes_it_and_its_files() {
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    s.create_run(&run(1)).expect("create");
    s.write(&run(1), "a.json", b"x").expect("write");
    s.delete_run(&run(1)).expect("delete");
    assert!(s.runs().expect("runs").is_empty());
    assert!(!tmp.path().join("flight").join(run(1).as_str()).exists());
}

#[test]
fn a_whole_run_goes_to_disk_and_the_next_start_applies_retention() {
    let tmp = Tmp::new();
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    for n in 1..=(MAX_RUNS as u64 + 2) {
        let mut f =
            Flight::start(store(&tmp), run(n), build.clone(), Scrubber::new(), 0).expect("start");
        f.event(Event::new(1, Kind::Action).with("action", Value::Code("nudge")))
            .expect("event");
        f.report(2, &ReportKind::Signal { number: 11 })
            .expect("report");
        f.finish(3).expect("finish");
    }
    let s = store(&tmp);
    let mut ids: Vec<RunId> = s.runs().expect("runs").into_iter().map(|r| r.id).collect();
    ids.sort();
    assert_eq!(ids.len(), MAX_RUNS);
    assert_eq!(
        ids[0],
        run(3),
        "the two oldest were deleted when the later runs started"
    );
    let names: Vec<String> = s
        .files(&run(12))
        .expect("files")
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(
        names,
        ["end.json", "events.jsonl", "meta.json", "report-01.json"]
    );
    let report: serde_json::Value =
        serde_json::from_slice(&s.read(&run(12), "report-01.json").expect("report")).expect("json");
    assert_eq!(report["detail"]["number"], 11);
}

#[cfg(unix)]
#[test]
fn a_store_that_keeps_live_runs_refuses_to_delete_one_that_looks_live() {
    use std::time::{Duration, SystemTime};
    let tmp = Tmp::new();
    let mut s = DirStore::new(tmp.path().join("flight"))
        .expect("store")
        .keep_live_runs();
    let root = tmp.path().join("flight");
    let age = |run: &RunId, days: u64| {
        let t = SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60 + 60);
        let dir = root.join(run.as_str());
        for e in fs::read_dir(&dir).expect("dir").flatten() {
            fs::File::open(e.path())
                .expect("open")
                .set_modified(t)
                .expect("set");
        }
        fs::File::open(&dir)
            .expect("open dir")
            .set_modified(t)
            .expect("set");
    };
    for n in 1..=4 {
        s.create_run(&run(n)).expect("create");
        s.write(&run(n), "meta.json", b"{}").expect("write");
    }
    s.write(&run(2), "end.json", b"{}").expect("end");
    age(&run(3), 2);
    age(&run(4), 0);
    assert_eq!(
        s.delete_run(&run(1)).expect_err("fresh, no end").0,
        "run looks live"
    );
    s.delete_run(&run(2)).expect("an ended run goes");
    s.delete_run(&run(3))
        .expect("a run with no end that nothing touched for two days goes");
    assert!(
        s.delete_run(&run(4)).is_err(),
        "one touched a minute ago is live"
    );
    let mut plain = DirStore::new(&root).expect("store");
    plain
        .delete_run(&run(1))
        .expect("a store that does not keep live runs deletes any");
}

#[test]
fn live_runs_are_kept_only_up_to_a_cap_so_a_crash_loop_cannot_grow_the_directory_without_bound() {
    use meldframe_flight::Flight;
    use meldframe_flight_os::MAX_LIVE_RUNS;
    let tmp = Tmp::new();
    let mut s = DirStore::new(tmp.path().join("flight")).expect("store");
    // 400 runs that ended by a crash: no end record, and just made, so every one looks live.
    for n in 1..=400 {
        s.create_run(&run(n)).expect("create");
        s.write(&run(n), "meta.json", b"{}").expect("write");
    }
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let started = std::time::Instant::now();
    let flight =
        Flight::start(s.keep_live_runs(), run(1_000), build, Scrubber::new(), 0).expect("start");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let mut ids: Vec<RunId> = flight
        .store()
        .runs()
        .expect("runs")
        .into_iter()
        .map(|r| r.id)
        .collect();
    ids.sort();
    assert_eq!(ids.len(), MAX_LIVE_RUNS + 1, "the cap and the new run");
    assert_eq!(
        ids[0],
        run(400 - MAX_LIVE_RUNS as u64 + 1),
        "the oldest went, the newest live ones stayed"
    );
    assert_eq!(
        flight.stuck_runs(),
        MAX_LIVE_RUNS,
        "and the start says how many it could not delete"
    );
}

#[test]
fn a_run_that_is_not_live_goes_whatever_the_cap_says_and_below_the_cap_a_live_one_stays() {
    let tmp = Tmp::new();
    let mut s = DirStore::new(tmp.path().join("flight"))
        .expect("store")
        .keep_live_runs();
    for n in 1..=3 {
        s.create_run(&run(n)).expect("create");
    }
    assert_eq!(
        s.delete_run(&run(1)).expect_err("live and under the cap").0,
        "run looks live"
    );
    s.write(&run(2), "end.json", b"{}").expect("end");
    s.delete_run(&run(2)).expect("ended");
}

#[cfg(unix)]
#[test]
#[allow(unsafe_code)]
fn an_append_or_a_read_of_a_named_pipe_planted_at_a_file_name_fails_and_does_not_wait() {
    use std::os::unix::ffi::OsStrExt;
    let tmp = Tmp::new();
    let mut s = store(&tmp);
    s.create_run(&run(1)).expect("create");
    let dir = tmp.path().join("flight").join(run(1).as_str());
    for (name, reader) in [("events.jsonl", false), ("meta.json", true)] {
        let path = dir.join(name);
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).expect("path");
        // SAFETY: `c` is a NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        // With a reader the open for writing succeeds, and then the file is not a regular one.
        let _held = reader.then(|| {
            std::os::unix::fs::OpenOptionsExt::custom_flags(
                fs::OpenOptions::new().read(true),
                libc::O_NONBLOCK,
            )
            .open(&path)
            .expect("reader")
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let mut s2 = s.clone();
        let run1 = run(1);
        std::thread::spawn(move || {
            let a = s2.append(&run1, name, b"x").is_err();
            let r = s2.read(&run1, name).is_err();
            let _ = tx.send((a, r));
        });
        let (append_failed, read_failed) = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("it did not wait for the pipe");
        assert!(append_failed && read_failed, "{name}");
    }
}
