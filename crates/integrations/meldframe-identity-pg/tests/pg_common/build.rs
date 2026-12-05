//! Values made from small numbers, for the tests of this crate (the contract keeps its own, which are private to it).
#![allow(dead_code)]

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    AttemptName, AttemptSecret, ClientId, GrantId, GrantTicket, IdentityStore, NewIds,
    NewLoginAttempt, NewSession, ReturnTo, SessionName, SessionSecret, SignIn, SignedIn,
    SignupPolicy, Subject, TokenClaim,
};

pub const ISSUER: &str = "https://id.example/";
/// A time inside what a store keeps: the origin of the tests that need a clock.
pub const T0: u64 = 1_700_000_000_000;
pub const MINUTE: u64 = 60_000;
pub const HOUR: u64 = 3_600_000;
pub const DAY: u64 = 86_400_000;
pub const OPEN: SignupPolicy = SignupPolicy::Open {
    max_people: 100_000,
};

pub fn limits() -> SessionLimits {
    SessionLimits::default()
}

pub fn subject(sub: &str) -> Subject {
    Subject::new(ISSUER, sub).expect("a plain subject")
}

pub fn ids(n: u8) -> NewIds {
    NewIds::from_entropy(&[n; 26])
}

/// A person number `n` under open sign-up: subject `user<n>`, ids from `n`.
pub fn person(store: &mut impl IdentityStore, n: u8) -> SignedIn {
    let claim = SignIn::new(subject(&format!("user{n}")), "Ada", ids(n), OPEN);
    store.sign_in(claim).expect("a person")
}

/// 32 bytes of entropy that differ for each `n`.
pub fn entropy(n: u32) -> [u8; 32] {
    let mut bytes = [0xA5u8; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    bytes[4] = 0x5A;
    bytes
}

pub fn secret(n: u32) -> SessionSecret {
    SessionSecret::from_entropy(&entropy(n)).expect("entropy")
}

pub fn session_name(n: u32) -> SessionName {
    secret(n).name()
}

pub fn attempt_secret(n: u32) -> AttemptSecret {
    AttemptSecret::from_entropy(&entropy(n)).expect("entropy")
}

pub fn attempt_name(n: u32) -> AttemptName {
    attempt_secret(n).name()
}

pub fn new_attempt(n: u32) -> NewLoginAttempt {
    NewLoginAttempt::new(
        &format!("state-{n:040}"),
        &format!("nonce-{n:040}"),
        &format!("verif-{n:040}"),
        ReturnTo::root(),
    )
    .expect("a sound attempt")
}

pub fn new_session(who: &SignedIn, n: u32) -> NewSession {
    NewSession::new(
        session_name(n),
        who.person.id.clone(),
        who.workspace.clone(),
        None,
    )
    .expect("a session")
}

pub fn client(id: &str) -> ClientId {
    ClientId::new(id).expect("a client id")
}

pub fn claim(who: &SignedIn, client_id: &str, iat: u64) -> TokenClaim {
    TokenClaim {
        subject: who.person.subject.clone(),
        client: client(client_id),
        iat_ms: iat,
    }
}

pub fn ticket(n: u8) -> GrantTicket {
    GrantTicket {
        id: GrantId::from_entropy(&[n; 13]),
        name: None,
    }
}
