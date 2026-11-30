//! Reports: what a panic, a signal and a lost GPU leave, and what they never hold.

use meldframe_flight::report::{MAX_FIRST_LINE, Payload, PayloadClass};
use meldframe_flight::{
    BuildInfo, Event, Flight, Kind, Location, MemStore, ReportKind, RunId, Scrubber, Store, Value,
};
use serde_json::{Value as Json, json};

const DEV_TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";
const FILE_TEXT: &str = "Q3 revenue plan, confidential";

fn flight(secrets: &[&str]) -> Flight<MemStore> {
    let mut scrubber = Scrubber::new();
    for s in secrets {
        scrubber.add_literal(s);
    }
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "aarch64-macos");
    Flight::start(MemStore::new(), RunId::from_start(1), build, scrubber, 0).expect("start")
}

fn report(f: &mut Flight<MemStore>, kind: &ReportKind) -> (String, Json) {
    let name = f.report(50, kind).expect("report").expect("written");
    let text = String::from_utf8(f.store().read(f.run(), &name).expect("read")).expect("utf8");
    let json = serde_json::from_str(&text).expect("json");
    (text, json)
}

fn kind_with(payload: Payload, file: &str, thread: Option<&str>) -> ReportKind {
    ReportKind::Panic {
        payload,
        location: Some(Location {
            file: file.to_owned(),
            line: 12,
            column: 5,
        }),
        thread: thread.map(str::to_owned),
    }
}

/// A panic as a release build keeps it: the class and the length of the message, not the message.
fn hidden(text: &str, file: &str, thread: Option<&str>) -> ReportKind {
    kind_with(Payload::hidden(PayloadClass::String, text), file, thread)
}

/// A panic as a build for developers keeps it: the first line too.
fn first_line(text: &str, file: &str, thread: Option<&str>) -> ReportKind {
    kind_with(
        Payload::with_first_line(PayloadClass::String, text),
        file,
        thread,
    )
}

#[test]
fn a_panic_report_has_what_a_person_needs_and_not_the_message() {
    let mut f = flight(&[]);
    f.event(Event::new(10, Kind::Action).with("action", Value::Code("nudge")))
        .expect("event");
    let message = "index out of bounds: the node Q3 revenue plan has no parent";
    let (text, v) = report(
        &mut f,
        &hidden(
            message,
            "crates/app/meldframe-app/src/machine.rs",
            Some("main"),
        ),
    );
    assert_eq!(
        (v["kind"].as_str(), v["schema"].as_u64()),
        (Some("panic"), Some(1))
    );
    assert_eq!(
        v["build"],
        json!({"version": "1.2.3", "build": "abcdef0123456789", "platform": "aarch64-macos"})
    );
    assert_eq!(
        v["detail"]["payload"],
        json!({"class": "string", "len": message.len()})
    );
    assert_eq!(
        v["detail"]["location"],
        json!({"file": "meldframe-app/src/machine.rs", "line": 12, "column": 5})
    );
    assert_eq!(v["detail"]["thread"], "main");
    assert_eq!(v["run"], RunId::from_start(1).as_str());
    assert!(
        !text.contains("revenue") && !text.contains("out of bounds"),
        "{text}"
    );
    let kinds: Vec<&str> = v["recent"]
        .as_array()
        .expect("recent")
        .iter()
        .map(|e| e["kind"].as_str().expect("kind"))
        .collect();
    assert_eq!(kinds, ["start", "action", "panic"]);
}

#[test]
fn the_first_line_is_kept_only_when_asked_for_and_is_scrubbed_and_cut() {
    let mut f = flight(&["hunter2hunter2"]);
    let message = format!(
        "called `Result::unwrap()` on an `Err` value: Http {{ url: \"https://u:pw@h.example/v1/live/f?token={DEV_TOKEN}\", \
         header: \"Authorization: Bearer abc123SECRET99\", env: MELDFRAME_TOKEN=short1, note: hunter2hunter2 }}\nsecond line"
    );
    let (text, v) = report(&mut f, &first_line(&message, "src/main.rs", None));
    for secret in [
        DEV_TOKEN,
        "abc123SECRET99",
        "short1",
        "hunter2hunter2",
        "u:pw",
        "0123456789abcdef",
        "second line",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    let kept = v["detail"]["payload"]["firstLine"]
        .as_str()
        .expect("first line");
    assert!(
        kept.contains("Result::unwrap()") && kept.chars().count() <= MAX_FIRST_LINE,
        "{kept}"
    );
    assert_eq!(v["detail"]["payload"]["len"], message.len());
    let (_, v) = report(&mut f, &hidden(&message, "src/main.rs", None));
    assert!(v["detail"]["payload"].get("firstLine").is_none());
}

#[test]
fn a_long_first_line_is_cut_and_a_hidden_character_cannot_hide_a_token() {
    let mut f = flight(&[]);
    let (_, v) = report(&mut f, &first_line(&"x ".repeat(50_000), "a.rs", None));
    assert!(
        v["detail"]["payload"]["firstLine"]
            .as_str()
            .expect("line")
            .chars()
            .count()
            <= MAX_FIRST_LINE
    );
    let hidden_text = "boom Bearer abc\u{200b}def12345\u{202e}ghi and mf_dev_0123\u{200d}456789abcdef0123456789abcdef";
    let (text, _) = report(
        &mut f,
        &first_line(hidden_text, "a.rs", Some("name\u{202e}d")),
    );
    for secret in [
        "abcdef12345ghi",
        "456789abcdef0123456789abcdef",
        "abc\u{200b}",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert!(!text.contains('\u{202e}') && !text.contains('\u{200b}'));
}

#[test]
fn a_file_text_the_shell_registered_is_removed_even_from_a_kept_first_line() {
    let mut f = flight(&[FILE_TEXT]);
    let (text, _) = report(
        &mut f,
        &first_line(&format!("node {FILE_TEXT} has no parent"), "a.rs", None),
    );
    assert!(!text.contains("Q3 revenue"), "{text}");
}

#[test]
fn a_report_never_names_a_home_directory() {
    for (path, shown) in [
        ("/home/alice/rune/src/lib.rs", "src/lib.rs"),
        ("/home/alice/src/lib.rs", "src/lib.rs"),
        (
            "/home/alice/.cargo/registry/src/index.crates.io-abc/serde-1.0/src/de/mod.rs",
            "mod.rs",
        ),
        ("C:\\Users\\bob\\proj\\src\\lib.rs", "src/lib.rs"),
        (
            "C:\\Users\\bob\\meldframe\\crates\\app\\meldframe-app\\src\\machine.rs",
            "meldframe-app/src/machine.rs",
        ),
        (
            "/Users/carol/Documents/meldframe/crates/core/meldframe-flight/tests/report.rs",
            "meldframe-flight/tests/report.rs",
        ),
        (
            "crates/core/meldframe-flight/src/lib.rs",
            "meldframe-flight/src/lib.rs",
        ),
        ("/home/alice/lib.rs", "lib.rs"),
        ("lib.rs", "lib.rs"),
    ] {
        let (text, v) = report(&mut flight(&[]), &hidden("x", path, None));
        assert_eq!(v["detail"]["location"]["file"], shown, "{path}");
        for person in ["alice", "bob", "carol", "Users", "home"] {
            assert!(!text.contains(person), "{person} in {text} for {path}");
        }
    }
}

#[test]
fn a_report_has_no_location_or_thread_when_there_is_none() {
    let mut f = flight(&[]);
    let kind = ReportKind::Panic {
        payload: Payload::hidden(PayloadClass::Other, ""),
        location: None,
        thread: None,
    };
    let (_, v) = report(&mut f, &kind);
    assert!(v["detail"]["location"].is_null() && v["detail"]["thread"].is_null());
    assert_eq!(v["detail"]["payload"], json!({"class": "other", "len": 0}));
}

#[test]
fn a_signal_and_a_lost_gpu_are_records_of_their_own() {
    let mut f = flight(&[]);
    let (_, sig) = report(&mut f, &ReportKind::Signal { number: 11 });
    assert_eq!(
        (sig["kind"].as_str(), sig["detail"]["number"].as_i64()),
        (Some("signal"), Some(11))
    );
    let (_, gpu) = report(
        &mut f,
        &ReportKind::GpuLost {
            reason: "device_lost",
        },
    );
    assert_eq!(
        (gpu["kind"].as_str(), gpu["detail"]["reason"].as_str()),
        (Some("gpu_lost"), Some("device_lost"))
    );
    assert_eq!(gpu["build"]["platform"], "aarch64-macos");
}

#[test]
fn the_build_fields_are_identifiers_and_a_hostile_one_is_marked() {
    let b = BuildInfo::new(
        "1.0 beta",
        "0123456789abcdef0123456789abcdef01234567",
        "linux\u{202e}",
    );
    assert_eq!((b.version.as_str(), b.platform.as_str()), ("[id]", "[id]"));
    assert_eq!(b.build, "0123456789abcdef");
    assert_eq!(BuildInfo::new("", "x", "y").version, "[id]");
}

#[test]
fn a_report_has_fixed_keys_and_no_free_text_unless_a_build_for_developers_asks() {
    for text in [
        "Bearer abcdefgh12345 in my node name",
        "failed to open Q3 revenue plan.fig",
    ] {
        let mut f = flight(&[]);
        f.event(Event::new(1, Kind::Error).with("why", Value::untrusted(text)))
            .expect("event");
        let (out, v) = report(&mut f, &ReportKind::Signal { number: 6 });
        let mut keys: Vec<&String> = v.as_object().expect("object").keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            ["build", "detail", "kind", "recent", "run", "schema", "tick"]
        );
        for word in [
            "abcdefgh12345",
            "node name",
            "Q3",
            "revenue",
            ".fig",
            "failed",
        ] {
            assert!(!out.contains(word), "{word} in {out}");
        }
    }
}
