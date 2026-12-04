//! The fixtures the contract cases share: ids, subjects, sessions, attempts and tokens made from small numbers.

use meldframe_auth::SessionLimits;

use crate::{
    Admission, AttemptName, AttemptSecret, ClientId, Grant, GrantId, GrantTicket, IdentityStore,
    NewIds, NewLoginAttempt, NewSession, ReturnTo, Session, SessionName, SessionSecret, SignIn,
    SignedIn, SignupPolicy, Subject, TierCap, TokenClaim,
};

/// The issuer of every subject the cases make, unless a case names another.
pub const ISSUER: &str = "https://id.example/";
/// A time well inside what a store can keep, in milliseconds: the origin of the cases that need a clock.
pub const T0: u64 = 1_700_000_000_000;
/// One minute, one hour, in milliseconds.
pub const MINUTE: u64 = 60_000;
/// One hour in milliseconds.
pub const HOUR: u64 = 3_600_000;
/// An open sign-up that does not meet its cap in a case.
pub const OPEN: SignupPolicy = SignupPolicy::Open {
    max_people: 100_000,
};

/// The default limits of a session: 8 hours idle and 24 hours absolute.
pub fn limits() -> SessionLimits {
    SessionLimits::default()
}

pub fn subject(sub: &str) -> Subject {
    Subject::new(ISSUER, sub).expect("a plain subject")
}

/// Ids made from one byte, so two numbers give two different people and workspaces.
pub fn ids(n: u8) -> NewIds {
    NewIds::from_entropy(&[n; 26])
}

pub fn sign_in(sub: &str, n: u8, policy: SignupPolicy) -> SignIn {
    SignIn::new(subject(sub), "Ada", ids(n), policy)
}

pub fn listed(store: &mut impl IdentityStore, sub: &str) {
    store.allow_subject(&subject(sub)).expect("allow");
}

/// A person number `n`: subject `user<n>`, ids from `n`, signed in under open sign-up.
pub fn person(store: &mut impl IdentityStore, n: u8) -> SignedIn {
    let claim = sign_in(&format!("user{n}"), n, OPEN);
    store.sign_in(claim).expect("a person")
}

/// 32 bytes of entropy that differ for each `n` and are never one byte repeated.
pub fn entropy(n: u32) -> [u8; 32] {
    let mut bytes = [0xA5u8; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    bytes[4] = 0x5A;
    bytes
}

pub fn session_name(n: u32) -> SessionName {
    SessionSecret::from_entropy(&entropy(n))
        .expect("entropy")
        .name()
}

pub fn attempt_name(n: u32) -> AttemptName {
    AttemptSecret::from_entropy(&entropy(n))
        .expect("entropy")
        .name()
}

/// A login attempt whose three secrets differ for each `n` and are 46 characters of the unreserved set.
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

/// A session of `who` that begins at `now` under the default limits.
pub fn begin(store: &mut impl IdentityStore, who: &SignedIn, n: u32, now: u64) -> Session {
    store
        .start_session(new_session(who, n), now, &limits())
        .expect("a session begins")
        .session
}

pub fn client(id: &str) -> ClientId {
    ClientId::new(id).expect("a client id")
}

/// A token of `who` for `client_id`, issued at `iat`.
pub fn claim(who: &SignedIn, client_id: &str, iat: u64) -> TokenClaim {
    TokenClaim {
        subject: who.person.subject.clone(),
        client: client(client_id),
        iat_ms: iat,
    }
}

/// The ticket of a grant that may be made: id from `n`, no name.
pub fn ticket(n: u8) -> GrantTicket {
    GrantTicket {
        id: GrantId::from_entropy(&[n; 13]),
        name: None,
    }
}

/// The grant a token of `who` for `client_id` makes: issued at `now` and judged at `now`, with the ticket `n`.
pub fn pending(
    store: &mut impl IdentityStore,
    who: &SignedIn,
    client_id: &str,
    now: u64,
    n: u8,
) -> Grant {
    match store.admit_token(&claim(who, client_id, now), &ticket(n), now) {
        Ok(Admission::Pending {
            grant,
            created: true,
        }) => grant,
        other => panic!("expected a new pending grant, got {other:?}"),
    }
}

/// A grant made pending at `now` and approved a moment later by `who` with Read only.
pub fn approved(
    store: &mut impl IdentityStore,
    who: &SignedIn,
    client_id: &str,
    now: u64,
    n: u8,
) -> Grant {
    let grant = pending(store, who, client_id, now, n);
    store
        .approve_grant(&who.person.id, &grant.id, TierCap::read_only(), now)
        .expect("approved")
}

/// What the grant table says of a token of `who` for `client_id` issued at `iat`, asked at `now`, with ticket `n`.
pub fn admit(
    store: &mut impl IdentityStore,
    who: &SignedIn,
    client_id: &str,
    iat: u64,
    now: u64,
    n: u8,
) -> Admission {
    store
        .admit_token(&claim(who, client_id, iat), &ticket(n), now)
        .expect("a verdict")
}

/// Whether session number `n` is found alive at `now` under the default limits.
pub fn alive(store: &impl IdentityStore, n: u32, now: u64) -> bool {
    store
        .find_session(&session_name(n), now, &limits())
        .expect("find")
        .is_some()
}
