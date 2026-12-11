//! The access token as Gatehouse issues it, and the one kind of token that is no bearer credential (ADR-0022, slice 6,
//! reconciled with Gatehouse's labs instance on 10 Dec 2026). The other rules are in `access_token.rs`.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::access::*;
use common::*;
use meldframe_oidc::{AccessError as E, TierMode, VerifyError as V};
use serde_json::json;

fn token_refused(e: V) -> Result<(), E> {
    Err(E::Token(e))
}

/// The access token of Gatehouse's provider as its documentation and the lead's captures describe it (not run against a
/// live Gatehouse): an RS256 JWT for the resource asked for, `aud` a list of the resource and the userinfo endpoint,
/// the client only in `azp` (no `client_id`), a `scope` string of the provider's own words, an `iss` with a path, one hour
/// of life, and no `nbf`, `cnf` or `email`.
#[test]
fn a_token_in_the_shape_gatehouse_issues_is_read() {
    let userinfo = "https://identity.example/api/auth/oauth2/userinfo";
    let gatehouse = changed(|c| {
        c.remove("client_id");
        c.insert("azp".into(), json!("claude_code_client"));
        c.insert("aud".into(), json!([AUD, userinfo]));
        c.insert("scope".into(), json!("openid profile email offline_access"));
        c.insert("sid".into(), json!("session-1"));
        c.remove("nbf");
        c.insert("exp".into(), json!(NOW - 10 + 3600));
    });
    let t = check_with(TierMode::Off, &gatehouse).unwrap();
    assert_eq!(
        (t.client_id(), t.subject(), t.expires_at()),
        ("claude_code_client", "gh_subject", NOW - 10 + 3600)
    );
    // The same token for another resource is refused, whatever else its list holds.
    let elsewhere = changed(|c| {
        c.insert("aud".into(), json!(["https://other.example/mcp", userinfo]));
    });
    assert_eq!(
        check_with(TierMode::Off, &elsewhere).map(|_| ()),
        token_refused(V::BadAudience)
    );
    // The provider's four words carry no tier, so with the tier words required it is refused, as before.
    assert_eq!(
        check_with(TierMode::Required, &gatehouse).map(|_| ()),
        Err(E::TierMissing)
    );
}

/// A sender-constrained token (a `cnf` claim: DPoP or mTLS, RFC 7800) is no bearer credential: this resource does not
/// check the proof, so it must not take the token as one.
#[test]
fn a_sender_constrained_token_is_not_taken_as_a_bearer_credential() {
    for cnf in [
        json!({"jkt": "thumbprint"}),
        json!({"x5t#S256": "x"}),
        json!({}),
        json!(null),
    ] {
        let payload = with_claim("cnf", cnf.clone());
        assert_eq!(
            check_with(TierMode::Off, &payload).map(|_| ()),
            Err(E::SenderConstrained),
            "{cnf}"
        );
    }
    // The negative twin: the same token with no `cnf` is read.
    assert!(check_with(TierMode::Off, &access_claims()).is_ok());
}
