//! The directory store and the recorder over it.

mod common;

use meldframe_flight::limits::MAX_RUNS;
use meldframe_flight::{BuildInfo, Event, Kind, RunId, Store, Value};
use meldframe_flight_os::{FsStore, Recorder};

fn build() -> BuildInfo {
    BuildInfo::new("0.0.0", "abcdef0123456789", "x86_64-linux")
}

#[test]
fn files_are_written_appended_read_listed_and_deleted() {
    let dir = common::folder("store");
    let mut s = FsStore::open(&dir).expect("open");
    let run = RunId::from_start(1);
    s.create_run(&run).expect("create");
    assert!(s.create_run(&run).is_err());
    s.write(&run, "meta.json", b"{}").expect("write");
    s.append(&run, "events.jsonl", b"a\n").expect("append");
    s.append(&run, "events.jsonl", b"b\n").expect("append");
    assert_eq!(s.read(&run, "events.jsonl").expect("read"), b"a\nb\n");
    let mut files = s.files(&run).expect("files");
    files.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(
        files
            .iter()
            .map(|f| (f.name.as_str(), f.bytes))
            .collect::<Vec<_>>(),
        [("events.jsonl", 4), ("meta.json", 2)]
    );
    assert_eq!(s.runs().expect("runs")[0].bytes, 6);
    s.delete_run(&run).expect("delete");
    assert!(s.runs().expect("runs").is_empty());
}

#[test]
fn a_name_that_could_leave_the_folder_is_refused_and_no_path_is_in_an_error() {
    let dir = common::folder("names");
    let mut s = FsStore::open(&dir).expect("open");
    let run = RunId::from_start(1);
    s.create_run(&run).expect("create");
    for bad in ["../x", "a/b", "..", "", "UP.json"] {
        assert!(s.write(&run, bad, b"x").is_err(), "{bad}");
        assert!(s.append(&run, bad, b"x").is_err(), "{bad}");
        assert!(s.read(&run, bad).is_err(), "{bad}");
    }
    assert!(!dir.parent().expect("parent").join("x").exists());
    let err = s.read(&run, "meta.json").expect_err("missing").to_string();
    assert!(
        !err.contains(dir.to_str().expect("utf8")) && !err.contains('/'),
        "{err}"
    );
}

#[test]
fn foreign_folders_and_links_are_not_runs_or_files() {
    let dir = common::folder("foreign");
    std::fs::create_dir(dir.join("not-a-run")).expect("dir");
    std::fs::write(
        dir.join("run-00000000000000000009"),
        b"a file, not a folder",
    )
    .expect("file");
    let mut s = FsStore::open(&dir).expect("open");
    let run = RunId::from_start(2);
    s.create_run(&run).expect("create");
    s.write(&run, "meta.json", b"{}").expect("write");
    std::fs::create_dir(dir.join(run.as_str()).join("sub")).expect("sub");
    #[cfg(unix)]
    {
        std::fs::write(dir.join("secret.txt"), b"the owner's secret").expect("secret");
        std::os::unix::fs::symlink(
            dir.join("secret.txt"),
            dir.join(run.as_str()).join("events.jsonl"),
        )
        .expect("link");
        assert!(
            s.read(&run, "events.jsonl").is_err(),
            "a link is not followed"
        );
    }
    assert_eq!(s.runs().expect("runs").len(), 1);
    assert_eq!(
        s.files(&run)
            .expect("files")
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["meta.json"]
    );
    s.delete_run(&run)
        .expect("a stray folder does not make a delete stick");
    assert!(!dir.join(run.as_str()).exists());
    #[cfg(unix)]
    assert!(
        dir.join("secret.txt").exists(),
        "the link was removed, not what it pointed to"
    );
}

#[test]
fn starting_applies_the_retention_rule_on_disk() {
    let dir = common::folder("retention");
    {
        let mut s = FsStore::open(&dir).expect("open");
        for n in 1..=12 {
            s.create_run(&RunId::from_start(n)).expect("create");
            s.write(&RunId::from_start(n), "meta.json", b"{}")
                .expect("write");
        }
    }
    let _rec = Recorder::start(&dir, build(), &[]).expect("start");
    let s = FsStore::open(&dir).expect("open");
    let mut ids: Vec<String> = s
        .runs()
        .expect("runs")
        .into_iter()
        .map(|r| r.id.as_str().to_owned())
        .collect();
    ids.sort();
    assert_eq!(ids.len(), MAX_RUNS);
    assert!(
        !ids.contains(&RunId::from_start(1).as_str().to_owned()),
        "the oldest went"
    );
    assert!(
        ids.contains(&RunId::from_start(12).as_str().to_owned()),
        "the newest old one stayed"
    );
}

#[test]
fn two_starts_in_one_millisecond_make_two_runs() {
    let dir = common::folder("twice");
    let a = Recorder::start(&dir, build(), &[]).expect("start");
    let b = Recorder::start(&dir, build(), &[]).expect("start");
    assert_ne!(a.run(), b.run());
    assert_eq!(
        FsStore::open(&dir)
            .expect("open")
            .runs()
            .expect("runs")
            .len(),
        2
    );
}

#[test]
fn events_reach_the_disk_scrubbed_and_the_run_ends_cleanly() {
    let dir = common::folder("events");
    let rec = Recorder::start(&dir, build(), &[common::DEV_TOKEN]).expect("start");
    rec.event(|tick| {
        Event::new(tick, Kind::Error).with(
            "why",
            Value::untrusted(format!("refused for {}", common::DEV_TOKEN)),
        )
    })
    .expect("event");
    rec.finish().expect("finish");
    let run = common::the_run(&dir);
    let log = std::fs::read_to_string(run.join("events.jsonl")).expect("log");
    assert!(log.contains("refused for [redacted]") && !log.contains("0123456789abcdef"));
    assert!(run.join("end.json").exists());
    assert_eq!(rec.root(), dir);
}
