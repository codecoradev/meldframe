//! The access token fixtures (ADR-0022, slice 6): the claims of a good token, one change at a time, and the check.
#![allow(dead_code)]

use super::*;
use meldframe_oidc::{AccessError as E, AccessRules, AccessToken, Resource, TierMode};
use serde_json::{Value, json};

pub const CLIENT_ID: &str = "claude_code_client";

pub fn resource() -> Resource {
    Resource::new(AUD).expect("a plain resource address")
}

/// The claims of a good access token for the resource `AUD`, a day or less long, issued ten seconds before `NOW`.
pub fn access_claims() -> Value {
    json!({"iss": ISS, "aud": AUD, "sub": "gh_subject", "client_id": CLIENT_ID,
           "scope": "openid offline_access", "jti": "j-1", "iat": NOW - 10, "exp": NOW + 3590})
}

pub fn changed(change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
    let mut c = access_claims();
    change(c.as_object_mut().unwrap());
    c
}

pub fn with_claim(name: &str, value: Value) -> Value {
    changed(|c| _ = c.insert(name.into(), value))
}

pub fn without(name: &str) -> Value {
    changed(|c| _ = c.remove(name))
}

pub fn scope_of(scope: &str) -> Value {
    with_claim("scope", json!(scope))
}

/// The header of a token that `typ` says is `typ`, or says nothing.
pub fn header_typ(typ: Option<&str>) -> Value {
    let mut h = json!({"alg": "RS256", "kid": key_a().kid});
    if let Some(typ) = typ {
        h["typ"] = json!(typ);
    }
    h
}

/// The whole check of a token signed by `key_a` with `header` over `payload`, at `now`, in `mode`.
pub fn check_full(
    mode: TierMode,
    header: &Value,
    payload: &Value,
    now: u64,
) -> Result<AccessToken, E> {
    let a = key_a();
    let t = token(a, header, payload);
    let resource = resource();
    let rules = AccessRules::new(ISS, &resource, now, mode).unwrap();
    meldframe_oidc::verify_access_token(&t, &jwks_of(&[a]), &rules)
}

pub fn check_with(mode: TierMode, payload: &Value) -> Result<AccessToken, E> {
    check_full(mode, &header_typ(Some("at+jwt")), payload, NOW)
}

/// The outcome in the default mode of the tests (the tier words off), the token dropped.
pub fn check(payload: &Value) -> Result<(), E> {
    check_with(TierMode::Off, payload).map(|_| ())
}
