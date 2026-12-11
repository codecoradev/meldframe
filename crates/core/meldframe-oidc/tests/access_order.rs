//! The order of the checks of an access token (ADR-0022, slice 6): each rule is judged after the one before it, so a
//! token with two faults says the first in the documented order and nothing else. The fixtures are `common/access.rs`.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::access::*;
use meldframe_oidc::{AccessError as E, ScopeError as S, TierMode, VerifyError as V};
use serde_json::{Map, Value, json};

type Fault = (&'static str, fn(&mut Map<String, Value>), E);

/// The faults in the documented order. Each is one change to the claims of a good token, judged in `Required` mode
/// (the only one that reads the `scope`), and the error it comes to alone.
fn faults() -> Vec<Fault> {
    vec![
        (
            "iss",
            |c| _ = c.insert("iss".into(), json!("https://evil.example")),
            E::Token(V::BadIssuer),
        ),
        (
            "events",
            |c| _ = c.insert("events".into(), json!({})),
            E::NotAnAccessToken,
        ),
        (
            "nonce",
            |c| _ = c.insert("nonce".into(), json!("n")),
            E::NotAnAccessToken,
        ),
        (
            "cnf",
            |c| _ = c.insert("cnf".into(), json!({"jkt": "t"})),
            E::SenderConstrained,
        ),
        ("sub", |c| _ = c.remove("sub"), E::SubjectMissing),
        ("client", |c| _ = c.remove("client_id"), E::ClientMissing),
        (
            "scope",
            |c| _ = c.insert("scope".into(), json!("")),
            E::Scope(S::Empty),
        ),
        (
            "jti",
            |c| _ = c.insert("jti".into(), json!(7)),
            E::Jti(meldframe_oidc::JtiError::Invalid),
        ),
        (
            "tier",
            |c| _ = c.insert("scope".into(), json!("openid")),
            E::TierMissing,
        ),
    ]
}

fn good() -> Value {
    with_claim("scope", json!("openid meldframe:read"))
}

fn outcome(payload: &Value) -> Result<(), E> {
    check_with(TierMode::Required, payload).map(|_| ())
}

#[test]
fn each_fault_alone_says_its_own_error() {
    assert_eq!(outcome(&good()), Ok(()));
    for (name, apply, error) in faults() {
        let mut p = good();
        apply(p.as_object_mut().unwrap());
        assert_eq!(outcome(&p), Err(error), "{name}");
    }
}

/// Every pair of faults, earlier and later in the documented order: the earlier one is the one said. The later fault is
/// applied first, so that where both change the `scope` it is the earlier rule's text that stands.
#[test]
fn faults_are_judged_in_the_documented_order() {
    let all = faults();
    for (i, earlier) in all.iter().enumerate() {
        for later in &all[i + 1..] {
            if earlier.2 == later.2 {
                continue; // `events` and `nonce` are one rule: the same error, in either order.
            }
            let mut p = good();
            (later.1)(p.as_object_mut().unwrap());
            (earlier.1)(p.as_object_mut().unwrap());
            assert_eq!(
                outcome(&p),
                Err(earlier.2),
                "{} must be judged before {}",
                earlier.0,
                later.0
            );
        }
    }
}

/// The rules of `verify` come before every claim of an access token, and the `scope` is not judged at all with the tiers
/// off, so a token whose only fault is its `scope` is good there.
#[test]
fn the_scope_comes_into_the_order_only_when_required() {
    let mut p = good();
    (faults()[6].1)(p.as_object_mut().unwrap());
    assert_eq!(check_with(TierMode::Off, &p).map(|_| ()), Ok(()));
    // With a later fault beside it, the tiers off say the later one: the scope is not in the way.
    p.as_object_mut().unwrap().insert("jti".into(), json!(7));
    assert_eq!(
        check_with(TierMode::Off, &p).map(|_| ()),
        Err(E::Jti(meldframe_oidc::JtiError::Invalid))
    );
}
