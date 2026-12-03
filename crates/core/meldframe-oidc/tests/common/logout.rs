//! The logout token fixtures (ADR-0022, slice 6): a good token's claims, one change at a time, and the check.
#![allow(dead_code)]

use super::id::EVENT;
use super::login::CLIENT;
use super::*;
use meldframe_oidc::{AcceptedLogout, LogoutError as E, LogoutRules, LogoutToken, ReplaySet};
use serde_json::{Value, json};

/// The clock of the logout tests.
pub const LOGOUT_NOW: u64 = NOW;

/// The header of a good logout token: `typ` is `logout+jwt` and is required.
pub fn logout_header(typ: Option<&str>) -> Value {
    let mut h = json!({"alg": "RS256", "kid": key_a().kid});
    if let Some(typ) = typ {
        h["typ"] = json!(typ);
    }
    h
}

/// The claims of a good logout token for the web client: issued ten seconds ago, a hundred seconds long.
pub fn logout_claims() -> Value {
    json!({"iss": ISS, "aud": CLIENT, "sub": "gh_subject", "sid": "sid-1", "jti": "j-logout-1",
           "iat": LOGOUT_NOW - 10, "exp": LOGOUT_NOW + 90, "events": {EVENT: {}}})
}

pub fn changed(change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
    let mut c = logout_claims();
    change(c.as_object_mut().unwrap());
    c
}

pub fn with_claim(name: &str, value: Value) -> Value {
    changed(|c| _ = c.insert(name.into(), value))
}

pub fn without(name: &str) -> Value {
    changed(|c| _ = c.remove(name))
}

pub fn with_events(events: Value) -> Value {
    with_claim("events", events)
}

/// The whole check of a token signed by `key_a` with `header` over `payload`, at `now`.
pub fn check_full(header: &Value, payload: &Value, now: u64) -> Result<LogoutToken, E> {
    let a = key_a();
    let t = token(a, header, payload);
    meldframe_oidc::verify_logout_token(
        &t,
        &jwks_of(&[a]),
        &LogoutRules::new(ISS, CLIENT, now).unwrap(),
    )
}

pub fn check_at(payload: &Value, now: u64) -> Result<LogoutToken, E> {
    check_full(&logout_header(Some("logout+jwt")), payload, now)
}

pub fn read(payload: &Value) -> Result<LogoutToken, E> {
    check_at(payload, LOGOUT_NOW)
}

/// The logout of a good token: what a fresh replay set makes of it, which is the one place its subject and session id
/// can be read.
pub fn accepted(payload: &Value) -> AcceptedLogout {
    ReplaySet::new()
        .accept(read(payload).unwrap(), LOGOUT_NOW)
        .unwrap()
}

/// The outcome of a payload, the token dropped.
pub fn check(payload: &Value) -> Result<(), E> {
    read(payload).map(|_| ())
}
