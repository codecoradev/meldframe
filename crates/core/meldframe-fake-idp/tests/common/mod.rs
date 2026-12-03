//! A fake, a consumer's view of it (the key set fetched and parsed, the rules of `meldframe-oidc` applied) and the
//! clock they share.
#![allow(dead_code)]

use meldframe_fake_idp::{Clock, FakeIdp, Reply, Settings, request};
use meldframe_oidc::{
    AccessRules, AccessToken, Attempt, IdToken, IdTokenRules, Jwks, Redeemed, Resource, TierMode,
    verify_access_token, verify_id_token,
};
use std::time::Duration;

/// The fake's clock, and the consumer's.
pub const NOW: u64 = 1_800_000_000;
pub const WEB: &str = "mf_web_client";
pub const AGENT: &str = "agent_client";
pub const RESOURCE: &str = "http://127.0.0.1:8080/mcp";
const WAIT: Duration = Duration::from_secs(5);

pub async fn start() -> FakeIdp {
    let settings = Settings {
        clock: Clock::fixed(NOW),
        ..Settings::default()
    };
    FakeIdp::start(settings)
        .await
        .expect("the fake starts on loopback")
}

pub async fn get(idp: &FakeIdp, path: &str) -> Reply {
    request("GET", &idp.url(path), &[], b"", WAIT)
        .await
        .expect("a reply")
}

pub async fn jwks(idp: &FakeIdp) -> Jwks {
    let reply = get(idp, "/jwks.json").await;
    assert_eq!(reply.status, 200);
    Jwks::parse(&reply.body).expect("a key set that meldframe-oidc takes")
}

/// A pending attempt of the web client, from fixed bytes.
pub fn attempt() -> Attempt {
    Attempt::begin(&std::array::from_fn(|i| (i * 3 + 1) as u8), NOW).expect("distinct bytes")
}

/// The consumer's whole check of an access token for `RESOURCE` from the fake, at `now`.
pub fn check_access(
    idp: &FakeIdp,
    jwks: &Jwks,
    token: &str,
    now: u64,
    mode: TierMode,
) -> Result<AccessToken, meldframe_oidc::AccessError> {
    let resource = Resource::new(RESOURCE).unwrap();
    let rules = AccessRules::new(idp.issuer(), &resource, now, mode).unwrap();
    verify_access_token(token, jwks, &rules)
}

/// The consumer's whole check of the ID token of a login of the web client, at `now`.
pub fn check_id(
    idp: &FakeIdp,
    jwks: &Jwks,
    token: &str,
    redeemed: &Redeemed,
    now: u64,
) -> Result<IdToken, meldframe_oidc::IdTokenError> {
    let rules = IdTokenRules::new(idp.issuer(), WEB, now, 3600).unwrap();
    verify_id_token(token, jwks, redeemed, &rules)
}
