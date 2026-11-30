//! The scrubber reads hostile text of megabytes in time that grows with the text, not with its square.

use std::time::{Duration, Instant};

use meldframe_flight::{REDACTED, Scrubber, scrub};

const LIMIT: Duration = Duration::from_secs(2);

/// The text of a million bytes, in time that grows with it, also with literals registered.
#[test]
fn registered_literals_do_not_make_a_big_text_slow() {
    let mut s = Scrubber::new();
    for n in 0..63 {
        assert!(s.add_literal(&format!("literal-number-{n:03}")));
    }
    assert!(s.add_literal(&"a".repeat(256)));
    let text = format!(
        "{} literal-number-007 {}",
        "a".repeat(1_000_000),
        "word ".repeat(100_000)
    );
    let started = Instant::now();
    let out = s.scrub(&text);
    assert!(started.elapsed() < LIMIT * 3, "{:?}", started.elapsed());
    assert!(!out.contains("literal-number-007"));
}

fn timed(text: &str) -> String {
    let started = Instant::now();
    let out = scrub(text);
    let took = started.elapsed();
    assert!(took < LIMIT, "{} bytes took {took:?}", text.len());
    out
}

#[test]
fn a_million_dotted_token_starts_are_one_token() {
    let out = timed(&"eyJ.".repeat(1_000_000));
    assert!(
        out.starts_with(REDACTED) && out.len() < 100,
        "{}",
        out.len()
    );
}

#[test]
fn a_very_long_run_and_a_very_long_dotted_run_are_taken_whole_without_reading_them() {
    for unit in ["a", "a.", "a/", "Ab1."] {
        let out = timed(&unit.repeat(300_000));
        assert!(out.len() < 100, "{unit}: {}", out.len());
    }
    let out = timed(&format!("key {} end", "Zz9".repeat(100_000)));
    assert_eq!(out, format!("key {REDACTED} end"));
}

#[test]
fn a_span_at_the_cap_is_read_and_one_over_it_is_taken() {
    let at = "z".repeat(8 * 1024);
    assert!(scrub(&at) == at, "a long word of letters is not a token");
    assert!(scrub(&format!("{at}z")) == REDACTED);
}

#[test]
fn text_made_of_nothing_but_hits_of_the_key_passes_is_read_once() {
    for unit in [
        "token=",
        "token:",
        "token=\"",
        "token=\\\"",
        "token='",
        "Authorization:",
        "bearer ",
        "bearer x",
        "password=Some(",
        "secret => ",
        "session=\\",
        "token=a",
        "https://",
        "://",
        "://@",
        "http://u:p/@",
        "authorization:[redacted]",
        "Cookie: [redacted] ",
        "token='[redacted]",
        "password=[redacted]x",
        "token=(",
        "token=[",
        "token={",
        "token=Some(",
        "token:\n",
        "token:\n  ",
        "--token ",
        "--api-key ",
        "<password>",
        "<password>x",
        "Bearer \"",
        "Bearer\u{a0}",
        "[(\"authorization\", ",
        "api-key:x\n",
        "token=\\\"a\\\\\\\"",
        "x-mf_dev_",
        "a-ghp_",
    ] {
        let out = timed(&unit.repeat(60_000));
        assert!(!out.is_empty() || unit.is_empty());
    }
}

#[test]
fn long_runs_of_the_characters_the_passes_stop_at_cost_one_read() {
    for unit in [
        "=",
        "\"",
        "\\",
        "'",
        " ",
        ",",
        ")",
        "\n",
        "ｔｏｋｅｎ＝",
        "ｔ",
        "\u{a0}",
        "(",
        "[",
        "{",
        "<",
        "-",
        "_",
        "-_",
    ] {
        timed(&unit.repeat(300_000));
    }
}

#[test]
fn a_hit_followed_by_a_value_with_no_end_is_redacted_to_the_end_once() {
    let text = format!("{} {}", "token=", "x".repeat(2_000_000));
    let out = timed(&text);
    assert!(out.len() < 100, "{}", out.len());
}

#[test]
fn the_json_scrub_of_a_big_line_is_linear_too() {
    let big = format!("{{\"m\":\"{}\"}}", "token=\\\"".repeat(200_000));
    let started = Instant::now();
    let out = Scrubber::new()
        .scrub_json_line(&big, &|_, _| false)
        .expect("json");
    assert!(started.elapsed() < LIMIT, "{:?}", started.elapsed());
    serde_json::from_str::<serde_json::Value>(&out).expect("still json");
}
