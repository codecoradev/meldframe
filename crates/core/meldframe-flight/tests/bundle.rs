//! The support bundle: built on request, scrubbed again, listed in a manifest.

use meldframe_flight::limits::*;
use meldframe_flight::{
    BuildInfo, Event, Flight, Kind, MANIFEST_FILE, MemStore, ReportKind, RunId, Scrubber, Store,
    Value, bundle, latest_run,
};
use serde_json::Value as Json;

const DEV_TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";

fn finished_run(ms: u64) -> Flight<MemStore> {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let mut f = Flight::start(
        MemStore::new(),
        RunId::from_start(ms),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start");
    f.event(Event::new(1, Kind::Action).with("action", Value::Code("select")))
        .expect("event");
    f.report(
        2,
        &ReportKind::GpuLost {
            reason: "device_lost",
        },
    )
    .expect("report");
    f.finish(3).expect("finish");
    f
}

fn manifest(b: &meldframe_flight::Bundle) -> Json {
    assert_eq!(b.files[0].name, MANIFEST_FILE, "the manifest comes first");
    serde_json::from_slice(&b.files[0].data).expect("manifest json")
}

#[test]
fn the_bundle_lists_what_is_in_it_and_says_it_was_not_sent() {
    let f = finished_run(1);
    let b = bundle(f.store(), &Scrubber::new(), f.run()).expect("bundle");
    let m = manifest(&b);
    let listed: Vec<&str> = m["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|f| f["name"].as_str().expect("name"))
        .collect();
    assert_eq!(
        listed,
        ["end.json", "events.jsonl", "meta.json", "report-01.json"]
    );
    let names: Vec<&str> = b.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "manifest.json",
            "end.json",
            "events.jsonl",
            "meta.json",
            "report-01.json"
        ]
    );
    let statement = m["statement"].as_str().expect("statement");
    assert!(statement.contains("Nothing was sent") && statement.contains("no file content"));
    assert_eq!(m["run"], f.run().as_str());
    assert_eq!(
        m["files"][1]["lines"], 4,
        "start, action, gpu_lost and stop"
    );
}

#[test]
fn a_secret_that_reached_the_log_by_mistake_is_not_in_the_bundle() {
    let mut f = finished_run(1);
    let run = f.run().clone();
    let mistake = format!(
        "{{\"t\":\"event\",\"tick\":9,\"kind\":\"notice\",\"fields\":{{\"raw\":\"Authorization: Bearer {DEV_TOKEN}\"}}}}\n\
         {{\"t\":\"event\",\"raw\":\"line with MELDFRAME_TOKEN=short1 and https://h.example/p?token=abc123456\"}}\n"
    );
    let mut store = f.store().clone();
    store
        .append(&run, "events.jsonl", mistake.as_bytes())
        .expect("append");
    store
        .write(
            &run,
            "meta.json",
            format!("{{\"leak\":\"{DEV_TOKEN}\"}}").as_bytes(),
        )
        .expect("write");
    let b = bundle(&store, &Scrubber::new(), &run).expect("bundle");
    for file in &b.files {
        let text = String::from_utf8(file.data.clone()).expect("text");
        for secret in [
            DEV_TOKEN,
            "0123456789abcdef0123456789abcdef",
            "short1",
            "abc123456",
        ] {
            assert!(!text.contains(secret), "{secret} in {}: {text}", file.name);
        }
    }
    let m = manifest(&b);
    let log = m["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["name"] == "events.jsonl")
        .expect("log");
    assert_eq!(log["scrubbedLines"], 2);
    f.finish(10).expect("still usable");
}

#[test]
fn the_bundle_takes_the_literals_of_the_caller_too() {
    let f = finished_run(1);
    let run = f.run().clone();
    let mut store = f.store().clone();
    store
        .append(
            &run,
            "events.jsonl",
            b"the file was called Q3 revenue plan\n",
        )
        .expect("append");
    let mut scrubber = Scrubber::new();
    scrubber.add_literal("Q3 revenue plan");
    let b = bundle(&store, &scrubber, &run).expect("bundle");
    assert!(
        b.files
            .iter()
            .all(|f| !String::from_utf8_lossy(&f.data).contains("revenue"))
    );
}

#[test]
fn a_file_the_recorder_did_not_write_stays_out() {
    let f = finished_run(1);
    let run = f.run().clone();
    let mut store = f.store().clone();
    store
        .write(
            &run,
            "notes.txt",
            format!("my token {DEV_TOKEN}").as_bytes(),
        )
        .expect("write");
    store.write(&run, "report-x.json", b"{}").expect("write");
    store.write(&run, "report-.json", b"{}").expect("write");
    let b = bundle(&store, &Scrubber::new(), &run).expect("bundle");
    assert!(
        b.files.iter().all(|f| f.name != "notes.txt"
            && f.name != "report-x.json"
            && f.name != "report-.json")
    );
    assert_eq!(
        manifest(&b)["skipped"].as_array().expect("skipped").len(),
        3
    );
    assert!(
        !String::from_utf8_lossy(&b.files[0].data).contains("notes.txt"),
        "the stray name is not listed either"
    );
}

#[test]
fn a_file_over_the_size_cap_and_a_binary_file_are_listed_as_skipped() {
    let f = finished_run(1);
    let run = f.run().clone();
    let mut store = f.store().clone();
    store
        .write(&run, "report-02.json", &vec![b'a'; MAX_BUNDLE_FILE + 1])
        .expect("write");
    store
        .write(&run, "report-03.json", &[0xff, 0xfe, 0x00])
        .expect("write");
    let b = bundle(&store, &Scrubber::new(), &run).expect("bundle");
    let m = manifest(&b);
    let why: Vec<&str> = m["skipped"]
        .as_array()
        .expect("skipped")
        .iter()
        .map(|s| s["why"].as_str().expect("why"))
        .collect();
    assert_eq!(why, ["too large", "not text"]);
    assert!(
        b.files
            .iter()
            .all(|f| f.name != "report-02.json" && f.name != "report-03.json")
    );
    let exact = vec![b'a'; MAX_BUNDLE_FILE];
    store.write(&run, "report-02.json", &exact).expect("write");
    let b = bundle(&store, &Scrubber::new(), &run).expect("bundle");
    assert!(
        b.files.iter().any(|f| f.name == "report-02.json"),
        "exactly the cap is taken"
    );
}

#[test]
fn a_line_over_the_line_cap_is_left_out_whole() {
    let f = finished_run(1);
    let run = f.run().clone();
    let mut store = f.store().clone();
    let long = format!("{{\"m\":\"token={}\"}}\n", "a".repeat(MAX_LINE));
    store
        .append(&run, "events.jsonl", long.as_bytes())
        .expect("append");
    store
        .append(
            &run,
            "events.jsonl",
            format!("{{\"m\":\"{}\"}}\n", "x".repeat(MAX_LINE - 9)).as_bytes(),
        )
        .expect("append");
    let b = bundle(&store, &Scrubber::new(), &run).expect("bundle");
    let m = manifest(&b);
    let log = m["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["name"] == "events.jsonl")
        .expect("log");
    assert_eq!(log["droppedLines"], 1);
    let text = String::from_utf8(
        b.files
            .iter()
            .find(|f| f.name == "events.jsonl")
            .expect("log")
            .data
            .clone(),
    )
    .expect("text");
    assert!(text.lines().all(|l| l.len() < MAX_LINE) && text.lines().count() == 5);
}

#[test]
fn the_latest_run_is_the_newest_and_a_store_with_none_has_none() {
    assert_eq!(latest_run(&MemStore::new()).expect("runs"), None);
    let mut store = MemStore::new();
    for ms in [5, 30, 7] {
        store.create_run(&RunId::from_start(ms)).expect("create");
    }
    assert_eq!(
        latest_run(&store).expect("runs"),
        Some(RunId::from_start(30))
    );
}

#[test]
fn a_bundle_of_a_missing_run_is_an_error() {
    assert!(bundle(&MemStore::new(), &Scrubber::new(), &RunId::from_start(1)).is_err());
}

fn json_lines_of(b: &meldframe_flight::Bundle) -> Vec<(String, String)> {
    b.files
        .iter()
        .flat_map(|f| {
            String::from_utf8(f.data.clone())
                .expect("text")
                .lines()
                .map(|l| (f.name.clone(), l.to_owned()))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn a_real_panic_report_with_its_recent_entries_reaches_the_bundle_whole() {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-unknown-linux-gnu");
    let mut f = Flight::start(
        MemStore::new(),
        RunId::from_start(7),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start");
    for i in 0..64u64 {
        f.event(
            Event::new(i, Kind::Action)
                .with("action", Value::Code("select"))
                .with("file", Value::id("file_dev")),
        )
        .expect("event");
    }
    let kind = ReportKind::Panic {
        payload: meldframe_flight::report::Payload::hidden(
            meldframe_flight::report::PayloadClass::Str,
            "boom",
        ),
        location: Some(meldframe_flight::Location {
            file: "src/machine.rs".into(),
            line: 12,
            column: 5,
        }),
        thread: Some("main".into()),
    };
    let name = f.report(99, &kind).expect("report").expect("written");
    let original = f.store().read(f.run(), &name).expect("read");
    assert!(
        original.len() > MAX_LINE,
        "the report is longer than a log line ({} bytes)",
        original.len()
    );
    let b = bundle(f.store(), &Scrubber::new(), f.run()).expect("bundle");
    let file = b
        .files
        .iter()
        .find(|x| x.name == name)
        .expect("the report is in the bundle");
    let v: Json = serde_json::from_slice(&file.data).expect("the bundled report parses");
    assert_eq!(v["detail"]["location"]["line"], 12);
    assert_eq!(v["detail"]["location"]["file"], "src/machine.rs");
    assert_eq!(v["recent"].as_array().expect("recent").len(), 64);
}

#[test]
fn every_line_of_every_bundled_file_parses_and_the_fixed_fields_survive() {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-unknown-linux-gnu");
    let run = RunId::from_start(1_764_400_000_000);
    let mut f =
        Flight::start(MemStore::new(), run.clone(), build, Scrubber::new(), 0).expect("start");
    f.event(
        Event::new(1, Kind::Error)
            .with(
                "message",
                Value::untrusted("server refused: missing token:"),
            )
            .with("code", Value::Code("unauthorized")),
    )
    .expect("event");
    f.event(Event::new(2, Kind::Frame).with("secrets", Value::Count(3)))
        .expect("event");
    f.report(
        3,
        &ReportKind::GpuLost {
            reason: "device_lost",
        },
    )
    .expect("report");
    f.finish(4).expect("finish");
    let b = bundle(f.store(), &Scrubber::new(), &run).expect("bundle");
    for (name, line) in json_lines_of(&b) {
        serde_json::from_str::<Json>(&line).unwrap_or_else(|e| panic!("{name}: {line}: {e}"));
    }
    let text = |n: &str| {
        String::from_utf8(b.files.iter().find(|f| f.name == n).expect(n).data.clone())
            .expect("text")
    };
    let meta: Json = serde_json::from_str(&text("meta.json")).expect("meta");
    assert_eq!(meta["run"], run.as_str());
    assert_eq!(meta["build"]["platform"], "x86_64-unknown-linux-gnu");
    assert_eq!(meta["build"]["build"], "abcdef0123456789");
    let log = text("events.jsonl");
    assert!(
        log.contains("missing token:"),
        "text that only ends in a key name is kept: {log}"
    );
    assert!(
        log.contains("\"secrets\":3"),
        "a count under a key named like a secret is kept: {log}"
    );
    let report: Json = serde_json::from_str(&text("report-01.json")).expect("report");
    assert_eq!(report["run"], run.as_str());
    assert_eq!(report["build"]["platform"], "x86_64-unknown-linux-gnu");
}

#[test]
fn a_line_that_is_not_json_is_left_out_not_scrubbed_into_the_file() {
    let f = finished_run(1);
    let run = f.run().clone();
    let mut store = f.store().clone();
    store
        .append(
            &run,
            "events.jsonl",
            b"plain text with MELDFRAME_TOKEN=short1\n",
        )
        .expect("append");
    store
        .append(
            &run,
            "events.jsonl",
            b"{\"a\":\"json with Bearer abcdefgh12345\"}\n",
        )
        .expect("append");
    let b = bundle(&store, &Scrubber::new(), &run).expect("bundle");
    let all: String = json_lines_of(&b)
        .into_iter()
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !all.contains("short1") && !all.contains("abcdefgh12345") && !all.contains("plain text"),
        "{all}"
    );
    for (name, line) in json_lines_of(&b) {
        serde_json::from_str::<Json>(&line).unwrap_or_else(|e| panic!("{name}: {line}: {e}"));
    }
    let m = manifest(&b);
    let log = m["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["name"] == "events.jsonl")
        .expect("log");
    assert_eq!(log["droppedLines"], 1);
}

#[test]
fn a_hand_planted_run_id_or_platform_that_is_not_one_is_scrubbed_like_any_text() {
    let f = finished_run(1);
    let run = f.run().clone();
    let mut store = f.store().clone();
    let token = "mf_dev_0123456789abcdef0123456789abcdef";
    store
        .write(
            &run,
            "meta.json",
            format!("{{\"run\":\"{token}\",\"build\":{{\"platform\":\"{token}\"}}}}").as_bytes(),
        )
        .expect("write");
    let b = bundle(&store, &Scrubber::new(), &run).expect("bundle");
    let meta = String::from_utf8(
        b.files
            .iter()
            .find(|f| f.name == "meta.json")
            .expect("meta")
            .data
            .clone(),
    )
    .expect("text");
    assert!(!meta.contains("0123456789abcdef"), "{meta}");
}
