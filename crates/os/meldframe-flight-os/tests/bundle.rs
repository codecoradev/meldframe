//! The support bundle as a folder.

mod common;

use meldframe_flight::{BuildInfo, Event, Kind, ReportKind, Value};
use meldframe_flight_os::{Recorder, write_bundle};

#[test]
fn a_bundle_is_a_new_folder_with_a_manifest_and_no_secret() {
    let dir = common::folder("bundle-store");
    let out = common::folder("bundle-out").join("support");
    let rec = Recorder::start(
        &dir,
        BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux"),
        &[],
    )
    .expect("start");
    rec.event(|t| Event::new(t, Kind::Notice).with("n", Value::Count(1)))
        .expect("event");
    rec.report(&ReportKind::GpuLost {
        reason: "device_lost",
    })
    .expect("report");
    rec.finish().expect("finish");
    // A secret that reached the log by mistake, written by hand under the recorder.
    let log = common::the_run(&dir).join("events.jsonl");
    let mut text = std::fs::read_to_string(&log).expect("log");
    text.push_str(&format!(
        "oops Authorization: Bearer {} and MELDFRAME_TOKEN=short1\n",
        common::DEV_TOKEN
    ));
    std::fs::write(&log, text).expect("write");
    std::fs::write(common::the_run(&dir).join("notes.txt"), common::DEV_TOKEN).expect("stray");

    let manifest = write_bundle(&dir, &out, &[]).expect("bundle");
    assert_eq!(manifest, out.join("manifest.json"));
    let mut names: Vec<String> = std::fs::read_dir(&out)
        .expect("dir")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "end.json",
            "events.jsonl",
            "manifest.json",
            "meta.json",
            "report-01.json"
        ]
    );
    for (path, body) in common::all_text(&out) {
        assert!(
            !body.contains("0123456789abcdef0123456789abcdef") && !body.contains("short1"),
            "{path:?}"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&out).expect("meta").permissions().mode() & 0o777,
            0o700
        );
    }
    assert!(
        write_bundle(&dir, &out, &[]).is_err(),
        "nothing is overwritten"
    );
}

#[test]
fn a_bundle_with_no_run_is_an_error_and_writes_nothing() {
    let dir = common::folder("bundle-empty");
    let out = dir.join("support");
    let err = write_bundle(&dir, &out, &[]).expect_err("no run");
    assert!(err.to_string().contains("no run"));
    assert!(!out.exists());
}

fn build() -> BuildInfo {
    BuildInfo::new("0.0.0", "abcdef0123456789", "x86_64-linux")
}

#[test]
fn the_bundle_function_refuses_a_secret_it_cannot_keep_too() {
    let dir = common::folder("literal-bundle");
    Recorder::start(&dir, build(), &[]).expect("start");
    let out = common::folder("literal-bundle-out").join("b");
    assert!(write_bundle(&dir, &out, &["no"]).is_err());
    assert!(!out.exists());
}

#[test]
fn the_bundle_of_a_recorder_is_its_own_run_and_not_the_newest_by_the_clock() {
    let dir = common::folder("current-run");
    let mine = Recorder::start(&dir, build(), &[]).expect("start");
    mine.event(|t| Event::new(t, Kind::Notice).with("who", Value::Code("mine")))
        .expect("event");
    std::thread::sleep(std::time::Duration::from_millis(5));
    let other =
        Recorder::start(&dir, build(), &[]).expect("a later run, as another process would make");
    other
        .event(|t| Event::new(t, Kind::Notice).with("who", Value::Code("other")))
        .expect("event");
    assert!(other.run() > mine.run());

    let out = common::folder("current-run-out");
    let manifest = mine.write_bundle(&out.join("mine")).expect("bundle");
    let m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).expect("manifest")).expect("json");
    assert_eq!(m["run"], mine.run().as_str());
    let log = std::fs::read_to_string(out.join("mine").join("events.jsonl")).expect("log");
    assert!(log.contains("mine") && !log.contains("other"), "{log}");

    let manifest = write_bundle(&dir, &out.join("latest"), &[]).expect("bundle");
    let m: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).expect("manifest")).expect("json");
    assert_eq!(
        m["run"],
        other.run().as_str(),
        "the function without a recorder takes the highest id"
    );
}
