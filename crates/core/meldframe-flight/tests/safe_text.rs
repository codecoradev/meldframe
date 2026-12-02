//! A token that hidden characters split into short pieces is still found, wherever the text is cut.

use meldframe_flight::{BuildInfo, Event, Flight, Kind, MemStore, RunId, Scrubber, Store, Value};

const ZWSP: char = '\u{200B}';
const SPLIT_TOKEN: &str =
    "SECRETabc123\u{200B}SECRETdef456\u{200B}SECRETghi789\u{200B}SECRETjkl000";

fn kept(text: &str) -> String {
    let mut f = Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        BuildInfo::new("1", "a", "p"),
        Scrubber::new(),
        0,
    )
    .expect("start");
    f.event(Event::new(1, Kind::Notice).with("m", Value::untrusted(text)))
        .expect("event");
    let log =
        String::from_utf8(f.store().read(f.run(), "events.jsonl").expect("log")).expect("utf8");
    log.lines().last().expect("a line").to_owned()
}

fn leaks(line: &str) -> bool {
    line.contains("SECRET")
}

#[test]
fn a_split_token_after_many_long_tokens_does_not_leave_a_prefix_at_the_cut() {
    // Seven 60-character tokens, each split in three by hidden characters, then the secret: once the first seven are
    // redacted the secret moves into the kept text, and the cut of the cleaned text used to fall in the middle of it.
    let mut text = String::new();
    for i in 0..7 {
        text.push_str(&format!(
            "aaaaaaaaaaaaaaaaaaa{i}{ZWSP}bbbbbbbbbbbbbbbbbbbb{ZWSP}cccccccccccccccccccc "
        ));
    }
    text.push_str(&"w ".repeat(16));
    text.push('x');
    text.push_str(SPLIT_TOKEN);
    let line = kept(&text);
    assert!(!leaks(&line), "{line}");
}

#[test]
fn a_split_token_after_a_long_run_of_hidden_characters_is_found() {
    // 2,550 hidden characters take 7,650 bytes: the pre-cut of the text walk used to stop inside the token.
    let text = format!("{}{SPLIT_TOKEN}", ZWSP.to_string().repeat(2_550));
    let line = kept(&text);
    assert!(!leaks(&line), "{line}");
}

#[test]
fn a_split_token_at_the_end_of_a_very_long_text_is_found() {
    let text = format!("{} {SPLIT_TOKEN}", "word ".repeat(20_000));
    let line = kept(&text);
    assert!(!leaks(&line), "{line}");
}

#[test]
fn a_split_key_and_a_split_prefix_are_found() {
    let line = kept(&format!(
        "to{ZWSP}ken=hunter2pw and mf{ZWSP}_dev_0123{ZWSP}456789abcdef0123456789abcdef"
    ));
    assert!(
        !line.contains("hunter2pw") && !line.contains("456789abcdef"),
        "{line}"
    );
}

#[test]
fn the_kept_text_is_still_cut_and_clean() {
    let line = kept(&format!("{}{ZWSP}", "ab ".repeat(500)));
    let v: serde_json::Value = serde_json::from_str(&line).expect("json");
    let m = v["fields"]["m"]["text"].as_str().expect("text");
    assert!(m.chars().count() <= 120 && !m.contains(ZWSP), "{m}");
}
