//! The ID token fixtures (ADR-0022, slice 5b): a good token's claims, one change at a time, and the check of the result.
#![allow(dead_code)]

use super::login::*;
use super::*;
use meldframe_oidc::{
    IdTokenError as E, IdTokenRules, MAX_ID_TOKEN_LIFETIME_SECS, Redeemed, Returned,
    VerifyError as V, verify_id_token,
};
use serde_json::{Value, json};

/// The clock of these tests: ten seconds into the attempt.
pub const ID_NOW: u64 = T0 + 10;
pub const EVENT: &str = "http://schemas.openid.net/event/backchannel-logout";

pub fn redeemed() -> Redeemed {
    attempt()
        .finish(
            Returned {
                state: STATE,
                iss: None,
            },
            ISS,
            T0 + 1,
        )
        .unwrap()
}

pub fn header(typ: Option<&str>) -> Value {
    let mut h = json!({"alg": "RS256", "kid": key_a().kid});
    if let Some(typ) = typ {
        h["typ"] = json!(typ);
    }
    h
}

/// The claims of a good ID token for the attempt of `attempt()`.
pub fn id_claims() -> Value {
    json!({"iss": ISS, "aud": CLIENT, "sub": "gh_subject", "sid": "sid-1", "nonce": NONCE,
           "iat": T0 + 5, "exp": T0 + 5 + 3600, "auth_time": T0 + 4})
}

pub fn changed(change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
    let mut c = id_claims();
    change(c.as_object_mut().unwrap());
    c
}

pub fn with_claim(name: &str, value: Value) -> Value {
    changed(|c| _ = c.insert(name.into(), value))
}

pub fn without(name: &str) -> Value {
    changed(|c| _ = c.remove(name))
}

pub fn rules(now: u64, max_lifetime: u64) -> IdTokenRules<'static> {
    IdTokenRules::new(ISS, CLIENT, now, max_lifetime).unwrap()
}

pub fn check_with(header: &Value, payload: &Value, now: u64) -> Result<(), E> {
    let a = key_a();
    let t = token(a, header, payload);
    let r = rules(now, MAX_ID_TOKEN_LIFETIME_SECS);
    verify_id_token(&t, &jwks_of(&[a]), &redeemed(), &r).map(|_| ())
}

pub fn check(payload: &Value) -> Result<(), E> {
    check_with(&header(Some("JWT")), payload, ID_NOW)
}

pub fn token_refused(e: V) -> Result<(), E> {
    Err(E::Token(e))
}
