//! The scrubber against hostile text: every secret shape the box names, and the text that must come through.

use meldframe_flight::{REDACTED, Scrubber, scrub};

const DEV_TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";

fn gone(text: &str, secret: &str) {
    let out = scrub(text);
    assert!(!out.contains(secret), "{secret:?} survived in {out:?}");
}

#[test]
fn a_bearer_token_in_an_error_message_goes() {
    gone(
        "request failed: Authorization: Bearer abc123SECRETvalue9",
        "abc123SECRETvalue9",
    );
    gone(
        "sent bearer   s3cr3t-value-xyz to the server",
        "s3cr3t-value-xyz",
    );
    gone(&format!("401 for BEARER {DEV_TOKEN}"), DEV_TOKEN);
}

#[test]
fn an_authorization_header_goes_whatever_its_scheme() {
    gone(
        "authorization: Basic dXNlcjpwYXNzd29yZA",
        "dXNlcjpwYXNzd29yZA",
    );
    gone(
        "Proxy request {\"Authorization\":\"Token zzTop99\"} refused",
        "zzTop99",
    );
    // A cookie whose name says nothing: only the rule for the header finds it.
    gone("Cookie: theme=dark; id=xyz9", "xyz9");
    gone("set-cookie: theme=dark; Max-Age=3", "Max-Age");
    gone("x-api-key: hunter2hunter2", "hunter2hunter2");
}

#[test]
fn a_header_value_stops_at_the_end_of_its_line() {
    let out = scrub("Authorization: Bearer abc.def\nstatus: 401");
    assert!(out.ends_with("status: 401"), "{out:?}");
}

#[test]
fn a_dev_token_alone_goes_by_its_shape() {
    gone(
        &format!("connect failed for {DEV_TOKEN} after 3 tries"),
        DEV_TOKEN,
    );
    gone(
        &format!("file {}", DEV_TOKEN.to_uppercase()),
        "0123456789ABCDEF",
    );
}

#[test]
fn keys_that_name_a_secret_lose_their_value() {
    for text in [
        "MELDFRAME_TOKEN=short1",
        "MELDFRAME_AGENT_TOKEN: short1",
        "config { token: \"short1\", file: \"f\" }",
        "{\"access_token\":\"short1\",\"n\":1}",
        "password = short1",
        "?api_key=short1&x=2",
        "client_secret='short1'",
    ] {
        gone(text, "short1");
    }
}

#[test]
fn a_scrubbed_json_line_is_still_json_and_keeps_its_other_fields() {
    let line = format!(r#"{{"token":"{DEV_TOKEN}","other":1,"auth":"Bearer abc12345678"}}"#);
    let out = scrub(&line);
    let v: serde_json::Value = serde_json::from_str(&out).expect("still json");
    assert_eq!(v["other"], 1);
    assert_eq!(v["token"], REDACTED);
}

#[test]
fn a_url_loses_its_user_query_and_fragment_and_keeps_host_and_path() {
    let out = scrub(
        "GET https://alice:p4ssw0rd@host.example:8443/v1/live/file_dev?after=3&sig=Zm9v#frag-secret failed",
    );
    assert!(out.contains("https://"), "{out}");
    assert!(out.contains("host.example:8443/v1/live/file_dev?"), "{out}");
    assert!(out.ends_with(" failed"), "{out}");
    for secret in ["alice", "p4ssw0rd", "after=3", "Zm9v", "frag-secret"] {
        assert!(!out.contains(secret), "{secret} in {out}");
    }
}

#[test]
fn a_url_in_a_quoted_text_does_not_swallow_what_follows() {
    let out = scrub(r#"{"url":"http://h.example/p?token=abc","code":401}"#);
    let v: serde_json::Value = serde_json::from_str(&out).expect("still json");
    assert_eq!(v["code"], 401);
}

#[test]
fn a_well_known_token_after_an_equals_sign_goes_whatever_the_key_is_called() {
    // The key is not named like a secret, so only the shape pass can find the token, and it must see it at its start.
    for secret in [
        "ghp_abcdefghijklmnopqrstuvwx",
        "sk-proj-abcdefghijkl",
        concat!("xox", "b-1234-abcdef-ghijk"),
        "mf_abcdefghijklmnopqrst",
    ] {
        gone(&format!("note=\"{secret}\" and more"), secret);
        gone(&format!("failed: id={secret}"), secret);
        gone(&format!("a=b&c={secret}&d=e"), secret);
    }
}

#[test]
fn a_quoted_value_with_an_escaped_quote_goes_whole() {
    let out = scrub(r#"{"token":"ab\"cd","next":"keep"}"#);
    assert!(!out.contains("ab") && !out.contains("cd"), "{out:?}");
    assert!(out.contains("keep"), "the next value stays: {out:?}");
}

#[test]
fn a_secret_in_a_json_text_that_is_itself_a_string_goes() {
    // Logged payloads are often JSON inside a JSON string, so the quotes around the key and the value are escaped.
    for text in [
        r#"{\"token\":\"abc123secretvalue\"}"#,
        r#"payload: "{\"password\": \"hunter2hunter2\", \"user\": \"anna\"}""#,
    ] {
        let out = scrub(text);
        assert!(
            !out.contains("abc123secretvalue") && !out.contains("hunter2hunter2"),
            "{out:?}"
        );
    }
    assert!(scrub(r#"{\"user\":\"anna\"}"#).contains("anna"));
}

#[test]
fn a_base64_text_with_padding_goes_whole() {
    let secret = "Zm9vYmFyYmF6cXV4MTIzNDU2Nzg5MGFiY2RlZg==";
    gone(&format!("blob={secret} end"), secret);
    gone(&format!("blob={secret} end"), "==");
}

#[test]
fn well_known_credential_shapes_go() {
    for secret in [
        "ghp_abcdefghijklmnopqrstuvwx",
        "sk-proj-abcdefghijkl",
        // Written in two pieces so that a secret scanner does not take the fixture for a real token.
        concat!("xox", "b-1234-abcdef-ghijk"),
        "AKIAIOSFODNN7EXAMPLE",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
        "Zm9vYmFyYmF6cXV4MTIzNDU2Nzg5MGFiY2RlZg",
    ] {
        gone(&format!("failed with {secret} here"), secret);
    }
}

#[test]
fn registered_literals_go_wherever_they_are() {
    let mut s = Scrubber::new();
    assert!(s.add_literal("my quarterly plan"));
    assert!(s.add_literal("hunter2"));
    let out =
        s.scrub("node name is My quarterly plan? no: my quarterly plan; also hunter2, hunter2!");
    assert!(
        !out.contains("my quarterly plan") && !out.contains("hunter2"),
        "{out}"
    );
    assert!(
        out.contains("My quarterly plan"),
        "a literal is exact: {out}"
    );
}

#[test]
fn a_literal_that_would_cut_words_or_floods_the_table_is_refused() {
    let mut s = Scrubber::new();
    assert!(!s.add_literal("abc"));
    assert!(s.add_literal("abcd"));
    assert!(!s.add_literal(&"x".repeat(257)));
    assert!(s.add_literal(&"y".repeat(256)));
    let mut full = Scrubber::new();
    for n in 0..64 {
        assert!(full.add_literal(&format!("secret-{n:03}")));
    }
    assert!(!full.add_literal("one-too-many"));
    assert!(
        full.add_literal("secret-000"),
        "a literal already held is not a new entry"
    );
}

#[test]
fn ordinary_text_comes_through_unchanged() {
    for text in [
        "connection lost after 3 retries at crates/core/meldframe-text/src/lib.rs:12:5",
        "token expired: reconnecting",
        "build 0123456789abcdef version 0.0.0+abcdef platform x86_64-linux",
        "Move 12 nodes to frame_17 (undo available)",
        "tokens of the design: 12 variables",
    ] {
        assert_eq!(scrub(text), text);
    }
}

#[test]
fn scrubbing_twice_changes_nothing() {
    let corpus = [
        format!(
            "Bearer abcdefgh12 {DEV_TOKEN} https://u:p@h/x?y=z#w token=abc12345 eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIx.sig"
        ),
        "Config { token: Some(\"hunter2pw\") } password=[redacted]x Cookie: [redacted] ".to_owned(),
        "token=[redacted][redacted] [redacted][redacted][redacted] authorization:[redacted]"
            .to_owned(),
        "abcdEFGH1234567890abcdEFGH12.ijklMNOP".to_owned(),
        "ghp_abcdefghijklmnop1234/QRSTuvwx5678abcd".to_owned(),
        "https://user:1234/5678@host/x?a=b#c https://u:p@h/".to_owned(),
        "Authorization: Bearer abc\nCookie: a=\"b\"; c=d\ntoken:\n  xyz".to_owned(),
        "ｔｏｋｅｎ＝ｈｕｎｔｅｒ２ｐｗ Bearer\u{a0}hunter2pw".to_owned(),
    ];
    for text in &corpus {
        let once = scrub(text);
        assert_eq!(scrub(&once), once, "{text:?}");
    }
}

#[test]
fn a_very_long_text_is_scrubbed_in_one_pass_without_blowing_up() {
    let text = format!(
        "{} Bearer abcdefgh12 {}",
        "token ".repeat(20_000),
        "x=1 ".repeat(20_000)
    );
    let out = scrub(&text);
    assert!(!out.contains("abcdefgh12"));
}
