//! The login flow's fixtures (ADR-0022, slice 5b): fixed entropy, a pending attempt and the settings of the web client.
#![allow(dead_code)]

use meldframe_oidc::Attempt;

/// The clock of the login tests.
pub const T0: u64 = 1_800_000_000;
pub const CLIENT: &str = "mf_web_client";
pub const AUTHORIZE: &str = "https://gatehouse.example/oauth/authorize";
pub const REDIRECT: &str = "https://meldframe.example/v1/auth/callback";

/// 96 distinct bytes: the state is the first 32, the nonce the next 32, the verifier the last 32.
pub fn entropy() -> [u8; 96] {
    std::array::from_fn(|i| i as u8)
}

pub const STATE: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
pub const NONCE: &str = "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8";
pub const VERIFIER: &str = "QEFCQ0RFRkdISUpLTE1OT1BRUlNUVVZXWFlaW1xdXl8";
/// The S256 challenge of `VERIFIER`.
pub const CHALLENGE: &str = "9F3IKnUj0Ul0zqBQ4wKOi_BqjuhVqdYwNOu0-57MIwU";

/// The attempt of `entropy()`, made at `T0`.
pub fn attempt() -> Attempt {
    Attempt::begin(&entropy(), T0).expect("distinct, varied bytes")
}
