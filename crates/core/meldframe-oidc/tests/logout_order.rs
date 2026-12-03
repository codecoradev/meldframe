//! The order of the checks of a logout token (ADR-0022, slice 6): each rule is judged after the one before it, so a token
//! with two faults says the first in the documented order and nothing else. The fixtures are `common/logout.rs`.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::login::CLIENT;
use common::logout::*;
use meldframe_oidc::{JtiError, LogoutError as E, VerifyError as V};
use serde_json::{Map, Value, json};

type Fault = (&'static str, fn(&mut Map<String, Value>), E);

/// The faults in the documented order, each one change to the claims of a good token and the error it comes to alone.
fn faults() -> Vec<Fault> {
    vec![
        (
            "iss",
            |c| _ = c.insert("iss".into(), json!("https://evil.example")),
            E::Token(V::BadIssuer),
        ),
        (
            "aud",
            |c| _ = c.insert("aud".into(), json!([CLIENT, "another-client"])),
            E::AudienceNotSole,
        ),
        ("events", |c| _ = c.remove("events"), E::EventsMissing),
        (
            "nonce",
            |c| _ = c.insert("nonce".into(), json!("n")),
            E::NoncePresent,
        ),
        (
            "azp",
            |c| _ = c.insert("azp".into(), json!("another-client")),
            E::AzpMismatch,
        ),
        (
            "sub",
            |c| _ = c.insert("sub".into(), json!("")),
            E::SubjectInvalid,
        ),
        (
            "sid",
            |c| _ = c.insert("sid".into(), json!("")),
            E::SidInvalid,
        ),
        (
            "neither",
            |c| {
                c.remove("sub");
                c.remove("sid");
            },
            E::NoSubjectOrSid,
        ),
        ("jti", |c| _ = c.remove("jti"), E::Jti(JtiError::Missing)),
    ]
}

#[test]
fn each_fault_alone_says_its_own_error() {
    assert_eq!(check(&logout_claims()), Ok(()));
    for (name, apply, error) in faults() {
        let mut p = logout_claims();
        apply(p.as_object_mut().unwrap());
        assert_eq!(check(&p), Err(error), "{name}");
    }
}

/// Every pair of faults, earlier and later in the documented order: the earlier one is the one said. The later fault is
/// applied first, so that where both change the same claim it is the earlier rule's change that stands.
#[test]
fn faults_are_judged_in_the_documented_order() {
    let all = faults();
    for (i, earlier) in all.iter().enumerate() {
        for later in &all[i + 1..] {
            let mut p = logout_claims();
            (later.1)(p.as_object_mut().unwrap());
            (earlier.1)(p.as_object_mut().unwrap());
            assert_eq!(
                check(&p),
                Err(earlier.2),
                "{} must be judged before {}",
                earlier.0,
                later.0
            );
        }
    }
}

/// `events` that is there and is wrong is the same rule as `events` missing, and comes before the nonce and the rest.
#[test]
fn a_wrong_events_is_judged_where_a_missing_one_is() {
    for events in [json!({}), json!({"other": {}}), json!([]), json!("x")] {
        let mut p = logout_claims();
        p["events"] = events.clone();
        p["nonce"] = json!("n");
        p["azp"] = json!("another-client");
        p["sub"] = json!("");
        p.as_object_mut().unwrap().remove("jti");
        assert_eq!(check(&p), Err(E::EventsInvalid), "{events}");
    }
}
