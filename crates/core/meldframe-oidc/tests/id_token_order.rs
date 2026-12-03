//! The order of the checks of an ID token (ADR-0022, slice 5b): each rule is judged after the one before it, so that a
//! token with two faults says the first in the documented order and nothing else. The fixtures are `common/id.rs`.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::id::*;
use common::login::*;
use meldframe_oidc::{IdTokenError as E, VerifyError as V};
use serde_json::{Value, json};

/// Two faults at once, each of the earlier rule and the later one: the first in the documented order is the one said.
#[test]
fn faults_are_judged_in_the_documented_order() {
    let stale = T0 - 100;
    let at = |payload: &Value| check(payload);
    let two = |a: (&str, Value), b: (&str, Value)| {
        changed(|c| {
            c.insert(a.0.into(), a.1);
            c.insert(b.0.into(), b.1);
        })
    };
    let gone = |name: &str, with_other: (&str, Value)| {
        let mut p = with_claim(with_other.0, with_other.1);
        p.as_object_mut().unwrap().remove(name);
        p
    };
    // The rules of `verify` come before every one below.
    let p = two(
        ("iss", json!("https://evil.example")),
        ("events", json!({})),
    );
    assert_eq!(at(&p), token_refused(V::BadIssuer));
    // `events` before the nonce, whether the nonce is missing, not a string or wrong.
    assert_eq!(
        at(&gone("nonce", ("events", json!({})))),
        Err(E::NotAnIdToken)
    );
    for bad in [json!(7), json!("other")] {
        assert_eq!(
            at(&two(("events", json!({})), ("nonce", bad))),
            Err(E::NotAnIdToken)
        );
    }
    // The same fault with a token issued before the attempt (and a life that still fits the cap).
    let old = |name: &str, value: Value| {
        let mut p = two((name, value), ("iat", json!(stale)));
        p["exp"] = json!(stale + 3600);
        p
    };
    // The nonce before `azp`, `sub`, `sid` and `iat`.
    let p = gone("nonce", ("azp", json!("other")));
    assert_eq!(at(&p), Err(E::NonceMissing));
    assert_eq!(
        at(&two(("nonce", json!("x")), ("azp", json!("other")))),
        Err(E::NonceMismatch)
    );
    assert_eq!(
        at(&two(("nonce", json!(7)), ("sub", json!("")))),
        Err(E::NonceInvalid)
    );
    assert_eq!(
        at(&two(("nonce", json!("x")), ("sid", json!("")))),
        Err(E::NonceMismatch)
    );
    assert_eq!(at(&old("nonce", json!("x"))), Err(E::NonceMismatch));
    // `azp` before `sub`, `sid` and `iat`.
    assert_eq!(
        at(&two(("azp", json!("other")), ("sub", json!("")))),
        Err(E::AzpMismatch)
    );
    assert_eq!(
        at(&two(("azp", json!("other")), ("sid", json!("")))),
        Err(E::AzpMismatch)
    );
    assert_eq!(at(&old("azp", json!("other"))), Err(E::AzpMismatch));
    // `sub` before `sid` and `iat`.
    assert_eq!(
        at(&two(("sub", json!("")), ("sid", json!("")))),
        Err(E::SubjectMissing)
    );
    assert_eq!(at(&old("sub", json!(""))), Err(E::SubjectMissing));
    // `sid` before `iat`.
    assert_eq!(at(&old("sid", json!(""))), Err(E::SidInvalid));
    // And the last rule alone says so.
    assert_eq!(at(&old("name", json!("x"))), Err(E::NotForThisAttempt));
}
