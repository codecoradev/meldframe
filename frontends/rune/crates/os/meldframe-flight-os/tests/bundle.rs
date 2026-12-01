//! The support bundle against a hostile log: a token, a document name and a message in every place a program puts text,
//! and the caps that keep a bundle small.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use meldframe_flight::report::{Payload, PayloadClass};
use meldframe_flight::{
    BuildInfo, Event, Flight, Kind, Location, ReportKind, RunId, Scrubber, Value,
};
use meldframe_flight_os::{
    DirStore, MAX_BUNDLE_BYTES, MAX_BUNDLE_LINES, MAX_BUNDLE_RUNS, build_bundle, build_bundle_with,
    write_bundle,
};
use serde_json::{Value as Json, json};

const TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";
/// Words that must not be in a bundle, whatever shape they were logged in.
const SECRETS: [&str; 9] = [
    TOKEN,
    "0123456789abcdef",
    "Quarterly",
    "Budget",
    "Q3-plan",
    "revenue",
    "confidential",
    "abcdefgh12345",
    "hunter2",
];

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "meldframe-bundle-{}-{}",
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

fn build() -> BuildInfo {
    BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux")
}

fn scrubber() -> Scrubber {
    let mut s = Scrubber::new();
    s.add_literal("hunter2hunter2");
    s
}

fn start(tmp: &Tmp, n: u64) -> Flight<DirStore> {
    let store = DirStore::new(tmp.0.join("flight")).expect("store");
    Flight::start(store, RunId::from_start(n), build(), scrubber(), 0).expect("start")
}

/// One run with text in every place: an error with a message, a one-word file name, a header, a secret, and each kind of
/// report, one of them from a build for developers.
fn hostile_run(tmp: &Tmp, n: u64) -> Flight<DirStore> {
    let mut f = start(tmp, n);
    f.event(
        Event::new(1, Kind::Error)
            .with(
                "why",
                Value::untrusted("failed to open Quarterly Budget 2027 revenue confidential"),
            )
            .with("name", Value::untrusted("Q3-plan.fig"))
            .with(
                "header",
                Value::untrusted("Authorization: Bearer abcdefgh12345"),
            )
            .with("pw", Value::untrusted("the password is hunter2hunter2"))
            .with("token", Value::untrusted(TOKEN))
            .with("code", Value::Code("not_found"))
            .with("file", Value::id("file_dev"))
            .with("count", Value::Count(7)),
    )
    .expect("event");
    let panic = |payload| ReportKind::Panic {
        payload,
        location: Some(Location {
            file: "crates/core/meldframe-flight/src/lib.rs".into(),
            line: 1,
            column: 1,
        }),
        thread: Some("export Quarterly Budget confidential".into()),
    };
    f.report(2, &panic(Payload::hidden(PayloadClass::String, "x")))
        .expect("report");
    f.report(
        3,
        &panic(Payload::with_first_line(
            PayloadClass::String,
            "failed on Quarterly Budget revenue",
        )),
    )
    .expect("report");
    f
}

fn bundle_json(tmp: &Tmp) -> (String, Json) {
    let store = DirStore::new(tmp.0.join("flight")).expect("store");
    let b = build_bundle(&store, &scrubber(), &build()).expect("bundle");
    let v = serde_json::from_str(&b.text).expect("a bundle parses");
    (b.text, v)
}

fn file<'a>(run: &'a Json, name: &str) -> &'a Json {
    run["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["name"] == name)
        .unwrap_or_else(|| panic!("{name} in {run}"))
}

#[test]
fn a_hostile_log_leaves_no_token_no_document_name_and_no_text_in_the_bundle() {
    let tmp = Tmp::new();
    let mut f = hostile_run(&tmp, 1);
    f.finish(9).expect("finish");
    drop(f);
    let (text, v) = bundle_json(&tmp);
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert_eq!(v["kind"], "support_bundle");
    assert_eq!(
        v["build"],
        json!({"version": "1.2.3", "build": "abcdef0123456789", "platform": "x86_64-linux"})
    );
    assert_eq!(v["runs"].as_array().expect("runs").len(), 1);
}

#[test]
fn the_typed_values_stay_and_each_text_is_its_length() {
    let tmp = Tmp::new();
    drop(hostile_run(&tmp, 1));
    let (_, v) = bundle_json(&tmp);
    let run = &v["runs"][0];
    assert_eq!(run["run"], "run-00000000000000000001");
    let log = file(run, "events.jsonl")["lines"]
        .as_array()
        .expect("lines")
        .clone();
    let error = log
        .iter()
        .find(|l| l["kind"] == "error")
        .expect("the error event");
    assert_eq!(error["fields"]["code"], "not_found");
    assert_eq!(error["fields"]["file"], "file_dev");
    assert_eq!(error["fields"]["count"], 7);
    let why = &error["fields"]["why"];
    assert_eq!(why["hidden"], "text");
    assert!(
        why["len"].as_u64().expect("len") > 10,
        "the length is kept: {why}"
    );
    assert_eq!(
        error["fields"]["name"]["hidden"], "text",
        "a one-word name is text too, because the log marks it"
    );
    assert_eq!(
        error["fields"]["token"],
        json!({"hidden": "text", "len": error["fields"]["token"]["len"]})
    );
    assert!(file(run, "meta.json")["json"]["build"]["version"] == "1.2.3");
}

#[test]
fn a_build_for_developers_report_is_stripped_of_its_first_line_and_its_thread_name() {
    let tmp = Tmp::new();
    drop(hostile_run(&tmp, 1));
    let (text, v) = bundle_json(&tmp);
    let reports: Vec<&Json> = v["runs"][0]["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter(|f| f["name"].as_str().is_some_and(|n| n.starts_with("report-")))
        .collect();
    assert_eq!(reports.len(), 2);
    for r in &reports {
        assert_eq!(r["json"]["kind"], "panic");
        assert_eq!(r["json"]["detail"]["thread"], "other");
        assert!(
            r["json"]["detail"]["payload"]
                .get("firstLine")
                .is_none_or(|l| l["hidden"] == "text"),
            "{r}"
        );
    }
    assert!(
        reports
            .iter()
            .any(|r| r["json"]["detail"]["payload"]["firstLine"]["hidden"] == "text")
    );
    assert!(!text.contains("failed on Quarterly"), "{text}");
}

#[test]
fn only_the_files_of_the_recorder_are_read_and_a_line_that_is_not_json_is_left_out() {
    let tmp = Tmp::new();
    let mut f = hostile_run(&tmp, 1);
    let run = f.run().clone();
    f.finish(9).expect("finish");
    drop(f);
    let dir = tmp.0.join("flight").join(run.as_str());
    fs::write(dir.join("notes.txt"), format!("my notes: {TOKEN}")).expect("stray file");
    fs::write(
        dir.join("report-03.json"),
        "not json at all Authorization: Bearer abcdefgh12345",
    )
    .expect("bad report");
    let mut log = fs::read_to_string(dir.join("events.jsonl")).expect("log");
    log.push_str("a raw line Authorization: Bearer abcdefgh12345\n{\"t\":\"event\",\"tick\":1,\"kind\":\"notice\"\n");
    fs::write(dir.join("events.jsonl"), log).expect("log");
    let store = DirStore::new(tmp.0.join("flight")).expect("store");
    let b = build_bundle(&store, &scrubber(), &build()).expect("bundle");
    assert!(b.lines_dropped >= 2, "{}", b.lines_dropped);
    let v: Json = serde_json::from_str(&b.text).expect("json");
    let names: Vec<&str> = v["runs"][0]["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|f| f["name"].as_str().expect("name"))
        .collect();
    assert!(!names.contains(&"notes.txt"), "{names:?}");
    assert_eq!(file(&v["runs"][0], "report-03.json")["skipped"], "unsafe");
    for secret in SECRETS {
        assert!(!b.text.contains(secret), "{secret} in {}", b.text);
    }
}

#[test]
fn only_the_newest_runs_go_in_and_the_newest_run_comes_first() {
    let tmp = Tmp::new();
    for n in 1..=(MAX_BUNDLE_RUNS as u64 + 2) {
        let mut f = start(&tmp, n);
        f.finish(1).expect("finish");
    }
    let (_, v) = bundle_json(&tmp);
    let runs: Vec<&str> = v["runs"]
        .as_array()
        .expect("runs")
        .iter()
        .map(|r| r["run"].as_str().expect("run"))
        .collect();
    assert_eq!(
        runs,
        [
            "run-00000000000000000005",
            "run-00000000000000000004",
            "run-00000000000000000003"
        ]
    );
}

#[test]
fn a_long_log_is_cut_to_its_newest_lines_and_the_bundle_says_so() {
    let tmp = Tmp::new();
    let mut f = start(&tmp, 1);
    for n in 0..(MAX_BUNDLE_LINES as u64 + 500) {
        f.event(Event::new(n, Kind::Frame).with("n", Value::Count(n)))
            .expect("event");
    }
    drop(f);
    let (_, v) = bundle_json(&tmp);
    let lines = file(&v["runs"][0], "events.jsonl")["lines"]
        .as_array()
        .expect("lines")
        .clone();
    assert_eq!(lines.len(), MAX_BUNDLE_LINES);
    assert_eq!(
        lines.last().expect("last")["fields"]["n"],
        MAX_BUNDLE_LINES as u64 + 499,
        "the newest line is the last"
    );
    assert_eq!(v["truncated"], true);
}

#[test]
fn the_bundle_never_passes_its_byte_cap_and_the_reports_come_first() {
    let tmp = Tmp::new();
    for n in 1..=3 {
        let mut f = start(&tmp, n);
        for i in 0..800u64 {
            let mut e = Event::new(i, Kind::Frame);
            for key in ["a", "b", "c", "d", "e", "f", "g", "h"] {
                e = e.with(
                    key,
                    Value::id("an-identifier-that-is-quite-long-for-an-id-0123456789"),
                );
            }
            f.event(e).expect("event");
        }
        for _ in 0..4 {
            f.report(5, &ReportKind::Signal { number: 11 })
                .expect("report");
        }
        f.finish(9).expect("finish");
    }
    let store = DirStore::new(tmp.0.join("flight")).expect("store");
    let whole = build_bundle(&store, &scrubber(), &build()).expect("bundle");
    assert!(
        whole.text.len() <= MAX_BUNDLE_BYTES && !whole.truncated,
        "{} bytes",
        whole.text.len()
    );
    let mut reports_at = Vec::new();
    for cap in [20_000, 60_000, 100_000] {
        let b = build_bundle_with(&store, &scrubber(), &build(), cap).expect("bundle");
        assert!(
            b.text.len() <= cap,
            "{} bytes over a cap of {cap}",
            b.text.len()
        );
        assert!(b.truncated, "{cap}");
        let v: Json = serde_json::from_str(&b.text).expect("json");
        assert_eq!(v["truncated"], true);
        let names: Vec<&str> = v["runs"][0]["files"]
            .as_array()
            .expect("files")
            .iter()
            .map(|f| f["name"].as_str().expect("name"))
            .collect();
        let reports = names.iter().filter(|n| n.starts_with("report-")).count();
        let first_other = names
            .iter()
            .position(|n| !n.starts_with("report-"))
            .unwrap_or(names.len());
        assert_eq!(
            first_other, reports,
            "the reports come before everything else: {names:?}"
        );
        assert!(reports >= 1, "{names:?}");
        reports_at.push(reports);
        if cap == 100_000 {
            let lines = file(&v["runs"][0], "events.jsonl")["lines"]
                .as_array()
                .expect("lines")
                .len();
            assert!(
                0 < lines && lines < 800,
                "the log is cut to what the budget holds: {lines}"
            );
        }
    }
    assert!(
        reports_at.windows(2).all(|w| w[0] <= w[1]) && reports_at[0] < 4,
        "a smaller cap keeps fewer reports: {reports_at:?}"
    );
    let small = build_bundle_with(&store, &scrubber(), &build(), 20_000).expect("bundle");
    let large = build_bundle_with(&store, &scrubber(), &build(), 250_000).expect("bundle");
    assert!(
        small.text.len() < large.text.len(),
        "a smaller cap keeps less"
    );
}

#[test]
fn writing_a_bundle_makes_a_private_new_file_and_never_replaces_one() {
    let tmp = Tmp::new();
    drop(hostile_run(&tmp, 1));
    let store = DirStore::new(tmp.0.join("flight")).expect("store");
    let b = build_bundle(&store, &scrubber(), &build()).expect("bundle");
    let out = tmp.0.join("support.json");
    write_bundle(&out, &b).expect("write");
    assert_eq!(fs::read_to_string(&out).expect("read"), b.text);
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&out).expect("meta").permissions())
            & 0o777,
        0o600
    );
    let err = write_bundle(&out, &b).expect_err("a second write is refused");
    assert!(
        err.to_string().contains("already exists") && !err.to_string().contains("support.json"),
        "{err}"
    );
    assert_eq!(
        fs::read_to_string(&out).expect("read"),
        b.text,
        "the first file is untouched"
    );
    let err =
        write_bundle(&tmp.0.join("no-such-dir").join("x.json"), &b).expect_err("no directory");
    assert!(!err.to_string().contains("no-such-dir"), "{err}");
}

#[test]
fn an_empty_store_gives_an_empty_bundle() {
    let tmp = Tmp::new();
    let store = DirStore::new(tmp.0.join("flight")).expect("store");
    let b = build_bundle(&store, &scrubber(), &build()).expect("bundle");
    let v: Json = serde_json::from_str(&b.text).expect("json");
    assert_eq!(
        (b.runs, b.files, v["runs"].as_array().map(Vec::len)),
        (0, 0, Some(0))
    );
}

#[test]
fn only_the_fixed_names_of_the_recorder_are_read_and_put_in_the_bundle_by_name() {
    let tmp = Tmp::new();
    let mut f = hostile_run(&tmp, 1);
    let run = f.run().clone();
    f.finish(9).expect("finish");
    drop(f);
    let dir = tmp.0.join("flight").join(run.as_str());
    for name in [
        "report-bad.json",
        "report-1.json",
        "report-001.json",
        "report-.json",
        "report-0a.json",
        "report-signal2.json",
        "meta2.json",
        "reports.json",
        "q3-plan-confidential.json",
    ] {
        fs::write(dir.join(name), "{}").expect("stray file");
    }
    fs::write(dir.join("report-signal.json"), "{\"kind\":\"signal\"}").expect("signal report");
    let (text, v) = bundle_json(&tmp);
    let names: Vec<&str> = v["runs"][0]["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|f| f["name"].as_str().expect("name"))
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        [
            "end.json",
            "events.jsonl",
            "meta.json",
            "report-01.json",
            "report-02.json",
            "report-signal.json"
        ],
        "{names:?}"
    );
    assert!(
        !text.contains("confidential") && !text.contains("q3-plan"),
        "{text}"
    );
}

#[test]
fn a_report_file_is_scrubbed_in_its_closed_fields_too() {
    let tmp = Tmp::new();
    let mut f = start(&tmp, 1);
    let run = f.run().clone();
    f.finish(9).expect("finish");
    drop(f);
    // A report written by an earlier build, or by hand, with a secret in a place a report keeps as given.
    let dir = tmp.0.join("flight").join(run.as_str());
    fs::write(
        dir.join("report-02.json"),
        "{\"schema\":1,\"kind\":\"gpu_lost\",\"detail\":{\"reason\":\"leaked hunter2hunter2 Authorization: Bearer abcdefgh12345\"}}",
    )
    .expect("report");
    let (text, v) = bundle_json(&tmp);
    for secret in ["hunter2hunter2", "abcdefgh12345"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert_eq!(
        file(&v["runs"][0], "report-02.json")["json"]["kind"],
        "gpu_lost"
    );
}
