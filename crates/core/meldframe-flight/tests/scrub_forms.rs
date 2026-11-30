//! The forms of a value after a name of a secret (found in the third review): groups, wrappers, line breaks, cookies,
//! nested escapes, the marker, numbers, prefixes after joins, literals, and the smaller leaks.

use meldframe_flight::{REDACTED, Scrubber, scrub};
use serde_json::Value;

fn gone(text: &str, secret: &str) -> String {
    let out = scrub(text);
    assert!(
        !out.contains(secret),
        "{secret:?} survived in {out:?} (from {text:?})"
    );
    out
}

#[test]
fn a_group_or_a_chain_of_wrappers_after_a_name_is_taken_whole() {
    for text in [
        "Config { tokens: [\"hunter2pw\", \"x\"] }",
        "Config { token: [\"hunter2pw\", \"x\"] }",
        "token: {\"value\": \"hunter2pw\"}",
        "Config { token: Token { value: \"hunter2pw\" } }",
        "token: Ok(Some(Box(Secret(\"hunter2pw\"))))",
        "password: (hunter2pw, 1)",
        "secret = Some(Vec([\"a\", \"hunter2pw\"]))",
        "token: [\"a ] b\", \"hunter2pw\"]",
    ] {
        gone(text, "hunter2pw");
    }
    let out = gone(
        "Config { token: Some(\"hunter2pw\"), file: \"f\" }",
        "hunter2pw",
    );
    assert!(out.contains("file: \"f\" }"), "{out}");
}

#[test]
fn a_value_on_a_later_line_is_found_in_pretty_debug_and_yaml() {
    for text in [
        "Config {\n    token: Some(\n        \"hunter2pw\",\n    ),\n}",
        "password:\n  hunter2pw",
        "password:\r\n\thunter2pw",
        "token: Secret {\n inner: \"hunter2pw\" }",
        "token:\n\n\"hunter2pw\"",
    ] {
        gone(text, "hunter2pw");
    }
}

#[test]
fn a_header_value_runs_to_the_end_of_the_line_quoted_cookie_values_included() {
    for text in [
        "Cookie: sid=\"hunter2pw\"; theme=dark",
        "Set-Cookie: id=\"hunter2pw\"; Max-Age=3",
        "Cookie: theme=dark; id=hunter2pw",
        "Authorization: Basic hunter2pw",
    ] {
        gone(text, "hunter2pw");
    }
    let out = gone(
        "{\"Authorization\":\"Basic hunter2pw\",\"n\":1}",
        "hunter2pw",
    );
    assert!(
        out.contains("\"n\":1"),
        "a quoted header value stops at its quote: {out}"
    );
    let out = gone("a Cookie: sid=\"hunter2pw\" b\nnext line", "hunter2pw");
    assert!(out.ends_with("next line"), "{out}");
}

#[test]
fn a_quote_inside_a_quoted_json_text_is_part_of_the_value() {
    gone(r#"{\"password\":\"hun\\\"ter2pw\"}"#, "ter2pw");
    gone(r#"{\"password\":\"hunter2pw\",\"n\":1}"#, "hunter2pw");
    let out = gone(r#"{\"password\":\"hun\\\"ter2pw\",\"n\":1}"#, "ter2pw");
    assert!(
        out.contains("\\\"n\\\":1"),
        "the text after the value stays: {out}"
    );
    gone(
        r#"say "hun\"ter2pw" password="a\"hunter2pw" end"#,
        "hunter2pw",
    );
}

#[test]
fn the_marker_and_what_sticks_to_it_are_not_the_same_thing() {
    gone("password=[redacted]hunter2pw", "hunter2pw");
    gone("token=\"[redacted]hunter2pw\"", "hunter2pw");
    gone("authorization:[redacted]hunter2pw", "hunter2pw");
    assert_eq!(scrub("password=[redacted] x"), "password=[redacted] x");
    assert_eq!(scrub("token=\"[redacted]\""), "token=\"[redacted]\"");
}

#[test]
fn a_registered_literal_inside_the_value_of_a_name_takes_the_whole_value() {
    let mut s = Scrubber::new();
    assert!(s.add_literal("hunter"));
    assert_eq!(s.scrub("password=hunter2pw, x"), "password=[redacted], x");
    assert_eq!(s.scrub("a hunter b"), "a [redacted] b");
}

#[test]
fn overlapping_literals_both_go_and_the_marker_cannot_be_registered() {
    let mut s = Scrubber::new();
    assert!(s.add_literal("abcdef") && s.add_literal("defghi"));
    assert_eq!(s.scrub("x abcdefghi y"), "x [redacted] y");
    let mut s = Scrubber::new();
    assert!(s.add_literal("aaaa"));
    assert_eq!(
        s.scrub("a aaaaaa a"),
        "a [redacted] a",
        "a literal that overlaps itself"
    );
    for refused in [
        "acted",
        "[redacted]",
        "[redacted] x",
        "x[redacted]",
        "edact",
        "redact",
        "dacted]",
    ] {
        assert!(!Scrubber::new().add_literal(refused), "{refused}");
    }
    let mut s = Scrubber::new();
    assert!(!s.add_literal("acte"));
    let once = s.scrub("token=x");
    assert_eq!(s.scrub(&once), once);
}

#[test]
fn a_prefix_of_a_credential_is_found_after_a_dash_or_an_underscore() {
    let dev = concat!("mf_dev_", "0123456789abcdef0123456789abcdef");
    gone(&format!("sent x-{dev} now"), "0123456789abcdef");
    gone(&format!("sent x_{dev} now"), "0123456789abcdef");
    gone(
        concat!("my-ghp_", "abcdefghijklmnopqrstuvwx"),
        "abcdefghijklmnop",
    );
    gone(concat!("a_sk-", "abcdefghijklmnopqr"), "abcdefghijkl");
    let known = Scrubber::new().scrub_known_form(&format!("x-{dev}"));
    assert!(!known.contains("0123456789abcdef"), "{known}");
    for text in [
        "risk-register-document",
        "task-sketch-abcdefghijkl",
        "my-skills-abcdefghijklmnopqrstuv",
    ] {
        assert_eq!(scrub(text), text);
    }
}

#[test]
fn smaller_leaks_that_the_third_review_found() {
    for text in [
        "send(Bearer \"hunter2pw\")",
        "Bearer\u{a0}hunter2pw",
        "Bearer\u{2003}hunter2pw",
        "ｂｅａｒｅｒ　hunter2pw",
        "Api-Key: abc hunter2pw",
        "x-api-key: abc hunter2pw",
        "[(\"authorization\", \"Basic hunter2pw\"), (\"accept\", \"x\")]",
        "argv: meldframe --token hunter2pw",
        "argv: meldframe --password=hunter2pw",
        "argv: meldframe --api-key hunter2pw",
        "<password>hunter2pw</password>",
        "<config><token>hunter2pw</token><x>1</x></config>",
        "https://user:1234/5678@host.example/x",
        "https://user:12#34@host.example/x",
        "https://user:pa/ss@host.example/x",
    ] {
        let out = gone(text, "hunter2pw");
        for piece in ["1234", "5678", "12#34", "pa/ss"] {
            assert!(!out.contains(piece), "{piece} in {out}");
        }
    }
    let out = scrub("https://user:1234/5678@host.example/x");
    assert!(out.contains("@host.example/x"), "the host stays: {out}");
    let out = scrub("<config><token>hunter2pw</token><x>1</x></config>");
    assert!(out.contains("<x>1</x></config>"), "{out}");
    for text in [
        "https://github.com/@octocat",
        "http://host.example:8080/@bob/page",
        "http://localhost:8080/@bob/page",
        "argv: meldframe --token-file path",
        "<author>anna</author>",
    ] {
        assert_eq!(scrub(text), text);
    }
}

#[test]
fn an_unquoted_value_with_a_delimiter_in_it_is_a_documented_limit() {
    assert_eq!(scrub("password=hun,ter2pw"), "password=[redacted],ter2pw");
}

#[test]
fn a_group_is_bounded_in_length_and_depth_and_never_cuts_a_character() {
    let long = format!("token=({}) after", "é".repeat(5_000));
    let out = scrub(&long);
    assert!(
        out.starts_with("token=[redacted]"),
        "{}",
        &out[..20.min(out.len())]
    );
    let deep = format!("token={}x{} after", "(".repeat(40), ")".repeat(40));
    let out = scrub(&deep);
    assert!(out.starts_with("token=[redacted]"), "{out}");
    let _ = scrub(&format!("token=(\"{}", "é".repeat(5_000)));
}

fn json(line: &str) -> Option<Value> {
    Scrubber::new()
        .scrub_json_line(line, &|_, _| false)
        .map(|out| serde_json::from_str(&out).expect("the output parses"))
}

#[test]
fn a_number_under_a_singular_name_of_a_secret_is_replaced_and_a_count_stays() {
    let v = json(r#"{"password":12345678,"token":1,"pwd":2,"api_key":3,"secret":4,"credential":5,"pass":6,"passwd":7}"#).expect("json");
    for key in [
        "password",
        "token",
        "pwd",
        "api_key",
        "secret",
        "credential",
        "pass",
        "passwd",
    ] {
        assert_eq!(v[key], REDACTED, "{key}");
    }
    let v = json(r#"{"tokens":12,"secrets":3,"credentials":0,"auth":{"pin":1234}}"#).expect("json");
    assert_eq!(
        (
            v["tokens"].as_u64(),
            v["secrets"].as_u64(),
            v["credentials"].as_u64()
        ),
        (Some(12), Some(3), Some(0))
    );
    assert_eq!(
        v["auth"]["pin"], REDACTED,
        "a number in an object under a singular name"
    );
    let v = json(r#"{"token":[1,"a",true,null,{"n":2}]}"#).expect("json");
    assert_eq!(
        v["token"],
        serde_json::json!([REDACTED, REDACTED, true, null, {"n": REDACTED}])
    );
}

#[test]
fn an_integer_too_big_for_64_bits_is_never_written_back_as_a_float() {
    assert_eq!(json(r#"{"n":123456789012345678901234567890}"#), None);
    assert_eq!(json(r#"{"token":123456789012345678901234567890}"#), None);
    assert!(
        json(r#"{"n":18446744073709551615,"m":-9223372036854775808}"#).is_some(),
        "64 bits fit"
    );
    let line = r#"{"n":18446744073709551615,"m":1}"#;
    assert_eq!(
        Scrubber::new()
            .scrub_json_line(line, &|_, _| false)
            .as_deref(),
        Some(r#"{"m":1,"n":18446744073709551615}"#)
    );
    // The check is a long run of digits in a line that also holds a float: such a line is refused, even if its integer fits.
    assert_eq!(json(r#"{"n":18446744073709551615,"f":0.5}"#), None);
}
