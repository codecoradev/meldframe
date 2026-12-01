//! Free text in a log line is marked as such, so that whoever reads the log (the support bundle) can leave it out
//! without guessing which strings are words of the program and which are text that arrived.

use meldframe_flight::limits::{MAX_LINE, MAX_TEXT};
use meldframe_flight::{BuildInfo, Event, Flight, Kind, MemStore, RunId, Scrubber, Store, Value};
use serde_json::{Value as Json, json};

fn flight() -> Flight<MemStore> {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start")
}

fn last_line(f: &Flight<MemStore>) -> (String, Json) {
    let log =
        String::from_utf8(f.store().read(f.run(), "events.jsonl").expect("log")).expect("utf8");
    let line = log.lines().last().expect("a line").to_owned();
    let json = serde_json::from_str(&line).expect("json");
    (line, json)
}

#[test]
fn a_free_text_field_is_an_object_with_one_key_and_the_typed_fields_are_as_before() {
    let mut f = flight();
    f.event(
        Event::new(5, Kind::Error)
            .with(
                "why",
                Value::untrusted("failed to open Q3 revenue plan.fig"),
            )
            .with("code", Value::Code("not_found"))
            .with("file", Value::id("file_dev"))
            .with("count", Value::Count(3))
            .with("again", Value::Bool(false)),
    )
    .expect("event");
    let (_, v) = last_line(&f);
    assert_eq!(
        v["fields"],
        json!({
            "why": {"text": "failed to open Q3 revenue plan.fig"},
            "code": "not_found",
            "file": "file_dev",
            "count": 3,
            "again": false,
        })
    );
}

#[test]
fn a_text_that_looks_like_a_marker_is_still_text_and_cannot_forge_a_typed_value() {
    let mut f = flight();
    f.event(
        Event::new(1, Kind::Notice)
            .with("a", Value::untrusted("{\"text\":\"x\"}"))
            .with("b", Value::untrusted("file_dev")),
    )
    .expect("event");
    let (_, v) = last_line(&f);
    assert_eq!(
        v["fields"]["a"],
        json!({"text": "{\"text\":\"x\"}"}),
        "a string stays a string inside the marker"
    );
    assert_eq!(
        v["fields"]["b"],
        json!({"text": "file_dev"}),
        "a text that has the shape of an id is still marked as text"
    );
}

#[test]
fn the_worst_event_with_the_marker_still_fits_the_line_cap() {
    let mut f = flight();
    let wide = "\u{10348}".repeat(MAX_TEXT * 2);
    let mut e = Event::new(u64::MAX, Kind::Notice);
    for key in [
        "field_a", "field_b", "field_c", "field_d", "field_e", "field_f", "field_g", "field_h",
    ] {
        e = e.with(key, Value::untrusted(wide.as_str()));
    }
    f.event(e).expect("event");
    assert_eq!(f.dropped(), 0);
    let (line, _) = last_line(&f);
    assert!(line.len() < MAX_LINE, "{}", line.len());
}
