//! What a report hides by default: the free text of the newest entries and the name of a thread, as the text of a panic
//! is hidden, and the one switch (a payload that keeps its first line) that brings them back for a build for developers.

use meldframe_flight::report::{Payload, PayloadClass};
use meldframe_flight::{
    BuildInfo, Event, Flight, Kind, Location, MemStore, ReportKind, RunId, Scrubber, Store, Value,
};
use serde_json::{Value as Json, json};

const TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";
const OPEN_FAILED: &str = "failed to open Q3 revenue plan.fig";
const THREAD_NAME: &str = "export Q3 revenue plan confidential.fig";

fn flight() -> Flight<MemStore> {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "aarch64-macos");
    Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start")
}

fn report(f: &mut Flight<MemStore>, kind: &ReportKind) -> (String, Json) {
    let name = f.report(50, kind).expect("report").expect("written");
    let text = String::from_utf8(f.store().read(f.run(), &name).expect("read")).expect("utf8");
    let json = serde_json::from_str(&text).expect("json");
    (text, json)
}

fn panic_kind(payload: Payload, thread: Option<&str>) -> ReportKind {
    ReportKind::Panic {
        payload,
        location: Some(Location {
            file: "crates/core/meldframe-flight/src/lib.rs".to_owned(),
            line: 1,
            column: 1,
        }),
        thread: thread.map(str::to_owned),
    }
}

/// An error logged with free text and with every typed kind of value.
fn log_the_error(f: &mut Flight<MemStore>) {
    f.event(
        Event::new(1, Kind::Error)
            .with("why", Value::untrusted(OPEN_FAILED))
            .with("count", Value::Count(7))
            .with("signed", Value::Int(-3))
            .with("retry", Value::Bool(true))
            .with("code", Value::Code("not_found"))
            .with("file", Value::id("file_dev")),
    )
    .expect("event");
}

fn error_fields(v: &Json) -> &Json {
    v["recent"]
        .as_array()
        .expect("recent")
        .iter()
        .find(|e| e["kind"] == "error")
        .map(|e| &e["fields"])
        .expect("the error event")
}

fn assert_no_free_text(text: &str) {
    for word in ["Q3", "revenue", ".fig", "failed to open", "confidential"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
}

#[test]
fn free_text_of_the_recent_entries_is_hidden_in_every_kind_of_report() {
    for kind in [
        ReportKind::Signal { number: 11 },
        ReportKind::GpuLost {
            reason: "device_lost",
        },
        panic_kind(Payload::hidden(PayloadClass::String, OPEN_FAILED), None),
    ] {
        let mut f = flight();
        log_the_error(&mut f);
        let (text, v) = report(&mut f, &kind);
        assert_no_free_text(&text);
        let fields = error_fields(&v);
        assert_eq!(
            fields["why"],
            json!({"hidden": "text", "len": OPEN_FAILED.len()}),
            "the field stays, with its length and no text"
        );
    }
}

#[test]
fn typed_values_of_the_recent_entries_are_kept() {
    let mut f = flight();
    log_the_error(&mut f);
    let (_, v) = report(&mut f, &ReportKind::Signal { number: 6 });
    let fields = error_fields(&v);
    assert_eq!(fields["count"], 7);
    assert_eq!(fields["signed"], -3);
    assert_eq!(fields["retry"], true);
    assert_eq!(fields["code"], "not_found");
    assert_eq!(fields["file"], "file_dev");
}

#[test]
fn the_log_keeps_its_text_and_only_the_report_hides_it() {
    let mut f = flight();
    log_the_error(&mut f);
    let log =
        String::from_utf8(f.store().read(f.run(), "events.jsonl").expect("log")).expect("utf8");
    assert!(log.contains("Q3 revenue plan"), "{log}");
    report(&mut f, &ReportKind::Signal { number: 6 });
    let (text, _) = report(&mut f, &ReportKind::Signal { number: 6 });
    assert_no_free_text(&text);
}

#[test]
fn a_build_for_developers_keeps_the_recent_text_scrubbed_and_cut() {
    let mut f = flight();
    f.event(Event::new(1, Kind::Error).with(
        "why",
        Value::untrusted(format!(
            "{OPEN_FAILED} Authorization: Bearer abcdefgh12345 {TOKEN} {}",
            "x".repeat(500)
        )),
    ))
    .expect("event");
    let (text, v) = report(
        &mut f,
        &panic_kind(Payload::with_first_line(PayloadClass::String, "boom"), None),
    );
    let why = error_fields(&v)["why"]["text"].as_str().expect("text kept");
    assert!(why.contains(OPEN_FAILED), "{why}");
    assert!(why.chars().count() <= 120, "{why}");
    for secret in ["abcdefgh12345", "0123456789abcdef0123456789abcdef"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn a_thread_name_is_hidden_unless_it_is_main() {
    for (name, shown) in [
        (Some(THREAD_NAME), json!("other")),
        (Some("main"), json!("main")),
        (Some("Main"), json!("other")),
        (None, Json::Null),
    ] {
        let mut f = flight();
        let (text, v) = report(
            &mut f,
            &panic_kind(Payload::hidden(PayloadClass::Str, "x"), name),
        );
        assert_eq!(v["detail"]["thread"], shown, "{name:?}");
        assert_no_free_text(&text);
    }
}

#[test]
fn a_build_for_developers_keeps_the_thread_name_scrubbed() {
    let mut f = flight();
    let kind = panic_kind(
        Payload::with_first_line(PayloadClass::Str, "boom"),
        Some("worker\u{202e} Bearer abcdefgh12345"),
    );
    let (text, v) = report(&mut f, &kind);
    let name = v["detail"]["thread"].as_str().expect("name kept");
    assert!(name.starts_with("worker"), "{name}");
    assert!(!text.contains("abcdefgh12345") && !text.contains('\u{202e}'));
}

#[test]
fn the_first_line_kept_is_the_first_line_and_nothing_after_it() {
    let mut f = flight();
    let kind = panic_kind(
        Payload::with_first_line(PayloadClass::String, "boom\nsecond secret line"),
        None,
    );
    let (text, v) = report(&mut f, &kind);
    assert_eq!(v["detail"]["payload"]["firstLine"], "boom");
    assert_eq!(
        v["detail"]["payload"]["len"],
        "boom\nsecond secret line".len()
    );
    assert!(
        !text.contains("second") && !text.contains("secret"),
        "{text}"
    );
}
