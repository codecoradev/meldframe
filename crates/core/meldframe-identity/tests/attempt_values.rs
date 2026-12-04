//! The values of a login attempt and of the return path it keeps: secrets, hostile input and the ten minutes of its life
//! (ADR-0022).

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_identity::{
    ATTEMPT_LIFE_MS, IdentityError, MAX_RETURN_TO, NewLoginAttempt, ReturnTo, attempt_live,
};

#[test]
fn a_return_path_is_a_relative_path_of_this_server_and_anything_else_is_the_root() {
    for good in ["/", "/files", "/files/one?x=1#y", "/a/b/c", "/%2e%2e"] {
        assert_eq!(ReturnTo::from_query(good).as_str(), good);
    }
    let too_long = format!("/{}", "a".repeat(MAX_RETURN_TO));
    let exact = format!("/{}", "a".repeat(MAX_RETURN_TO - 1));
    assert_eq!(ReturnTo::from_query(&exact).as_str(), exact);
    for bad in [
        "",
        "files",
        "//evil.example",
        "///",
        "/a//b",
        "https://evil.example/",
        "http:/evil",
        "\\evil",
        "/\\evil",
        "/a\\b",
        "/a\u{202e}b",
        "/a\u{200b}b",
        "/a\nb",
        "/a\tb",
        "/a\u{0}b",
        "javascript:alert(1)",
        too_long.as_str(),
    ] {
        assert_eq!(ReturnTo::from_query(bad), ReturnTo::root(), "{bad:?}");
    }
}

fn secret(c: char, n: usize) -> String {
    std::iter::repeat_n(c, n).collect()
}

#[test]
fn an_attempt_needs_three_sound_distinct_secrets() {
    let (s, n, v) = (secret('s', 43), secret('n', 43), secret('v', 43));
    let ok = |s: &str, n: &str, v: &str| NewLoginAttempt::new(s, n, v, ReturnTo::root());
    assert!(ok(&s, &n, &v).is_ok());
    assert!(ok(&secret('s', 128), &n, &v).is_ok());
    assert!(ok(&secret('s', 42), &n, &v).is_err());
    assert!(ok(&secret('s', 129), &n, &v).is_err());
    assert!(ok(&s, &secret('n', 42), &v).is_err());
    assert!(ok(&s, &n, &secret('v', 129)).is_err());
    // The alphabet is the unreserved set of RFC 3986.
    assert!(ok(&format!("{}-._~", secret('s', 40)), &n, &v).is_ok());
    for bad in ['+', '/', '=', ' ', '%', '\u{e9}', '\u{202e}', '\n', '\u{0}'] {
        let mut broken = secret('s', 43);
        broken.pop();
        broken.push(bad);
        assert_eq!(
            ok(&broken, &n, &v).err(),
            Some(IdentityError::BadAttempt),
            "{bad:?}"
        );
    }
    // Equal secrets are one draw used twice.
    assert_eq!(ok(&s, &s, &v).err(), Some(IdentityError::BadAttempt));
    assert_eq!(ok(&s, &n, &s).err(), Some(IdentityError::BadAttempt));
    assert_eq!(ok(&s, &n, &n).err(), Some(IdentityError::BadAttempt));
}

#[test]
fn an_attempt_prints_nothing_of_its_secrets() {
    let attempt = NewLoginAttempt::new(
        &secret('s', 43),
        &secret('n', 43),
        &secret('v', 43),
        ReturnTo::root(),
    )
    .unwrap();
    let shown = format!("{attempt:?}");
    assert!(
        !shown.contains(&secret('s', 20)) && !shown.contains(&secret('v', 20)),
        "{shown}"
    );
    let begun = attempt.begun(77);
    let shown = format!("{begun:?}");
    assert!(
        !shown.contains(&secret('n', 20)) && shown.contains("77"),
        "{shown}"
    );
}

#[test]
fn an_attempt_is_live_for_ten_minutes_and_not_when_it_is_far_ahead_of_the_clock() {
    assert_eq!(ATTEMPT_LIFE_MS, 600_000);
    let created = 1_000_000;
    assert!(attempt_live(created, created));
    assert!(attempt_live(created + ATTEMPT_LIFE_MS - 1, created));
    assert!(!attempt_live(created + ATTEMPT_LIFE_MS, created));
    assert!(!attempt_live(u64::MAX, created));
    // Ahead of the clock by the leeway: live. One more: not.
    assert!(attempt_live(created - 60_000, created));
    assert!(!attempt_live(created - 60_001, created));
    assert!(attempt_live(0, 60_000));
    assert!(!attempt_live(0, 60_001));
    assert!(attempt_live(u64::MAX, u64::MAX));
}
