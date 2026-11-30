//! Forms of a secret that the first scrubber missed (found in review), and the scrubber of a JSON line.

use meldframe_flight::{REDACTED, Scrubber, scrub};
use serde_json::{Value, json};

fn gone(text: &str, secret: &str) {
    let out = scrub(text);
    assert!(!out.contains(secret), "{secret:?} survived in {out:?}");
}

#[test]
fn a_secret_inside_a_debug_wrapper_goes() {
    gone("Config { token: Some(\"hunter2pw\") }", "hunter2pw");
    gone("Config { token: Some(Secret(\"hunter2pw\")) }", "hunter2pw");
    gone("Config { token: Some(hunter2pw) }", "hunter2pw");
    gone("password = Ok('hunter2pw')", "hunter2pw");
    let out = scrub("Config { token: Some(\"hunter2pw\"), file: \"f\" }");
    assert!(out.contains("file: \"f\""), "{out}");
}

#[test]
fn an_arrow_and_an_assignment_are_separators() {
    gone("token => hunter2pw", "hunter2pw");
    gone("{ \"secret\" => \"hunter2pw\" }", "hunter2pw");
    gone("password := hunter2pw", "hunter2pw");
}

#[test]
fn more_names_of_a_secret_lose_their_value() {
    for text in [
        "pass=hunter2pw",
        "pwd=hunter2pw",
        "auth=hunter2pw",
        "session=hunter2pw",
        "sessionid=hunter2pw",
        "session_id: hunter2pw",
        "passphrase: hunter2pw",
        "private_key=hunter2pw",
        "client_secret: hunter2pw",
        "secret_key=hunter2pw",
    ] {
        gone(text, "hunter2pw");
    }
    for text in ["author: Bob", "passed: 3", "sessions open: 3"] {
        assert_eq!(scrub(text), text);
    }
}

#[test]
fn fullwidth_forms_are_read_as_ascii_and_the_text_around_them_is_kept() {
    gone("ｔｏｋｅｎ=hunter2pw", "hunter2pw");
    gone("token＝hunter2pw", "hunter2pw");
    gone("ｔｏｋｅｎ：hunter2pw", "hunter2pw");
    gone("password=ｈｕｎｔｅｒ２ｐｗ", "ｈｕｎｔｅｒ");
    let out = scrub("héllo wörld ｔｏｋｅｎ=hunter2pw and ünïcode");
    assert_eq!(
        out,
        format!("héllo wörld ｔｏｋｅｎ={REDACTED} and ünïcode")
    );
    gone("Authorization：Bearer hunter2pw", "hunter2pw");
}

#[test]
fn a_password_with_a_slash_in_a_url_goes_and_a_path_with_an_at_sign_stays() {
    let out = scrub("GET https://user:pa/ss@host.example/v1 failed");
    assert!(!out.contains("pa/ss") && !out.contains("user:"), "{out}");
    assert!(out.contains("host.example/v1 failed"), "{out}");
    for text in [
        "https://github.com/@octocat",
        "http://host.example:8080/@bob/page",
        "https://example.com/v1/files/f?x=1",
    ] {
        let out = scrub(text);
        assert!(
            out.starts_with(&text[..text.find('?').unwrap_or(text.len())]),
            "{text} -> {out}"
        );
    }
}

#[test]
fn a_long_base64_or_dotted_token_is_found_and_paths_and_versions_stay() {
    gone(
        "secret abcdEFGH/ijklMNOP/qrstUVWX/yz012345/6789",
        "ijklMNOP",
    );
    gone("sent abcdEFGH.ijklMNOP.qrstUVWX.yz012345 here", "ijklMNOP");
    gone(
        "blob QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo=1234/5678+abcdEFGH==",
        "QUJDREVG",
    );
    for text in [
        "crates/core/meldframe-text/src/charset.rs:123:45",
        "/home/user/wt/mf-flight/crates/core/meldframe-flight/tests/scrub.rs",
        "version 1.2.3 build 2024.11.29",
        "https://example.com/v1/live/file_dev",
        "src/Components/Button2/Index.tsx",
        "meldframe_flight::scrub::tests::a_long_name",
    ] {
        assert_eq!(scrub(text), text);
    }
}

#[test]
fn scrubbing_the_new_forms_twice_changes_nothing() {
    let text = "token => Some(\"hunter2pw\") ｔｏｋｅｎ=abc12345 https://u:pa/ss@h/x?y=z abcdEFGH.ijklMNOP.qrstUVWX.yz012345";
    let once = scrub(text);
    assert_eq!(scrub(&once), once);
}

fn json_line(s: &Scrubber, line: &str) -> Value {
    let out = s
        .scrub_json_line(line, &|_, _| false)
        .expect("json in, json out");
    serde_json::from_str(&out).expect("the output parses")
}

#[test]
fn a_json_line_keeps_its_structure_and_keys_and_scrubs_the_strings() {
    let s = Scrubber::new();
    let line = json!({
        "t": "event", "tick": 3, "secrets": 3, "ok": true, "none": null,
        "fields": {"message": "server refused: missing token:", "raw": "Authorization: Bearer abcdefgh12345", "list": ["a b", "mf_dev_0123456789abcdef0123456789abcdef"]},
    })
    .to_string();
    let v = json_line(&s, &line);
    assert_eq!(
        v["secrets"], 3,
        "a number under a key that names a secret stays"
    );
    assert_eq!(v["tick"], 3);
    assert_eq!(v["fields"]["message"], "server refused: missing token:");
    assert_eq!(v["fields"]["raw"], format!("Authorization: {REDACTED}"));
    assert_eq!(v["fields"]["list"][0], "a b");
    assert_eq!(v["fields"]["list"][1], REDACTED);
    assert!(v["none"].is_null() && v["ok"] == true);
}

#[test]
fn a_string_under_a_key_that_names_a_secret_is_replaced_whatever_it_looks_like() {
    let v = json_line(
        &Scrubber::new(),
        r#"{"token":"short1","client_secret":"x","Cookie":"a=b","other":"short1"}"#,
    );
    assert_eq!(
        (
            v["token"].as_str(),
            v["client_secret"].as_str(),
            v["Cookie"].as_str()
        ),
        (Some(REDACTED), Some(REDACTED), Some(REDACTED))
    );
    assert_eq!(v["other"], "short1");
}

#[test]
fn escapes_and_text_that_would_break_a_json_line_come_out_as_json() {
    let s = Scrubber::new();
    let line = json!({"m": "line\nbreak \"quoted\" token: \\ end", "n": "tab\there"}).to_string();
    let v = json_line(&s, &line);
    assert_eq!(v["m"], "line\nbreak \"quoted\" token: \\ end");
    let hostile = json!({"m": "token=\"a\\\"b\" } , {"}).to_string();
    let out = s.scrub_json_line(&hostile, &|_, _| false).expect("json");
    serde_json::from_str::<Value>(&out).expect("still json");
}

#[test]
fn text_that_is_not_one_json_value_is_refused_not_scrubbed() {
    let s = Scrubber::new();
    for bad in [
        "",
        "plain text token=abc",
        "{\"a\":",
        "{\"a\":1} trailing",
        &"[".repeat(500),
    ] {
        assert_eq!(s.scrub_json_line(bad, &|_, _| false), None, "{bad:?}");
    }
}

#[test]
fn valid_json_nests_to_sixteen_levels_and_no_deeper() {
    let s = Scrubber::new();
    let ok = format!("{}1{}", "[".repeat(16), "]".repeat(16));
    assert_eq!(
        s.scrub_json_line(&ok, &|_, _| false).as_deref(),
        Some(ok.as_str())
    );
    let deep = format!("{}1{}", "[".repeat(17), "]".repeat(17));
    assert_eq!(
        s.scrub_json_line(&deep, &|_, _| false),
        None,
        "valid JSON, one level too deep"
    );
    let deep_key = format!(
        "{}{}",
        r#"{"token":"#,
        format!("{}1{}", "[".repeat(16), "]".repeat(16)) + "}"
    );
    assert_eq!(
        s.scrub_json_line(&deep_key, &|_, _| false),
        None,
        "also under a secret-named key"
    );
}

#[test]
fn a_dotted_token_below_the_span_cap_is_taken_by_the_rule_for_the_prefix() {
    // Three short pieces: none is a token by itself, so only the prefix rule for the whole dotted span takes it.
    let text = concat!("a eyJhbGciOiJIUzI1NiJ9", ".e.s b");
    assert_eq!(scrub(text), "a [redacted] b");
    assert_eq!(scrub("eyJ.e.s"), "eyJ.e.s", "too short for the prefix rule");
}

#[test]
fn a_value_the_caller_keeps_is_not_taken_for_a_token_by_its_length_alone() {
    let mut s = Scrubber::new();
    s.add_literal("hunter2pw");
    let line = r#"{"run":"run-00000000000000000007","platform":"x86_64-unknown-linux-gnu","other":"x86_64-unknown-linux-gnu","build":"hunter2pw","leak":"mf_dev_0123456789abcdef0123456789abcdef"}"#;
    let keep = |key: &str, _: &str| matches!(key, "run" | "platform" | "build" | "leak");
    let out = s.scrub_json_line(line, &keep).expect("json");
    let v: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["run"], "run-00000000000000000007");
    assert_eq!(v["platform"], "x86_64-unknown-linux-gnu");
    assert_eq!(
        v["other"], REDACTED,
        "a value that is not kept is read by every rule"
    );
    assert_eq!(v["build"], REDACTED, "a literal goes from a kept value");
    assert_eq!(
        v["leak"], REDACTED,
        "a prefix of a credential goes from a kept value"
    );
}

#[test]
fn the_json_scrub_is_idempotent() {
    let s = Scrubber::new();
    let line = json!({"a": "Bearer abcdefgh12345", "b": ["token=zzzz9999 https://u:p@h/x?y=z"]})
        .to_string();
    let once = s.scrub_json_line(&line, &|_, _| false).expect("json");
    assert_eq!(
        s.scrub_json_line(&once, &|_, _| false).as_deref(),
        Some(once.as_str())
    );
}

#[test]
fn everything_under_a_secret_named_key_is_replaced_whatever_its_shape() {
    // A short value has no shape of a token, so only the name of the key can find it; the key may hold a list or an
    // object and not a string, and the nested names are then no matter.
    let s = Scrubber::new();
    let line = json!({
        "tokens": ["short1", "x"],
        "credentials": {"pw": "short1", "inner": {"deep": ["short2"]}},
        "count": {"secrets": 3},
        "plain": ["keep me"],
    })
    .to_string();
    let v = json_line(&s, &line);
    let text = v.to_string();
    assert!(
        !text.contains("short1") && !text.contains("short2"),
        "{text}"
    );
    assert_eq!(v["tokens"], json!(["[redacted]", "[redacted]"]));
    assert_eq!(v["credentials"]["inner"]["deep"], json!(["[redacted]"]));
    assert_eq!(v["count"]["secrets"], json!(3), "a number stays a number");
    assert_eq!(v["plain"], json!(["keep me"]));
}
