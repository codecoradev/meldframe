//! `IdentitySessions` under a real `SessionAuthenticator`: the lookup over the identity store, driven by a clock the test
//! moves, and every way a session could outlive its end (ADR-0022, slice 7b).

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use meldframe_auth::{
    AuthError, Authenticator, Credential, SessionAuthenticator, SessionLimits, SessionLookup,
    SessionRef, TOUCH_EVERY_MS,
};
use meldframe_identity::{
    IdentitySessions, IdentityStore, MAX_SESSIONS_PER_PERSON, MemoryIdentity, NewIds, NewSession,
    SessionName, SessionSecret, SignIn, SignedIn, SignupPolicy, Subject, sha256_hex,
};

const T0: u64 = 1_700_000_000_000;
const LIMITS: SessionLimits = SessionLimits {
    idle_ms: 8 * 3_600_000,
    absolute_ms: 24 * 3_600_000,
};

fn now<F: Future>(f: F) -> F::Output {
    match std::pin::pin!(f)
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("the future was not ready"),
    }
}

struct World {
    store: Arc<Mutex<MemoryIdentity>>,
    clock: Arc<AtomicU64>,
    auth: SessionAuthenticator<Arc<IdentitySessions<MemoryIdentity>>>,
    lookup: Arc<IdentitySessions<MemoryIdentity>>,
}

fn world() -> World {
    let store = Arc::new(Mutex::new(MemoryIdentity::new()));
    let clock = Arc::new(AtomicU64::new(T0));
    let c = clock.clone();
    let wall: meldframe_auth::WallClock = Arc::new(move || c.load(SeqCst));
    let lookup = Arc::new(IdentitySessions::new(store.clone(), wall.clone(), LIMITS));
    let auth = SessionAuthenticator::new(lookup.clone(), wall, LIMITS);
    World {
        store,
        clock,
        auth,
        lookup,
    }
}

impl World {
    fn at(&self, ms: u64) {
        self.clock.store(ms, SeqCst);
    }

    fn person(&self, n: u8) -> SignedIn {
        let claim = SignIn::new(
            Subject::new("https://id.example/", &format!("user{n}")).unwrap(),
            "Ada",
            NewIds::from_entropy(&[n; 26]),
            SignupPolicy::Open { max_people: 100 },
        );
        self.store.lock().unwrap().sign_in(claim).unwrap()
    }

    /// Begin a session of `who` at the clock and give back the cookie value the browser would hold.
    fn session(&self, who: &SignedIn, n: u8) -> (SessionSecret, meldframe_identity::Started) {
        let mut bytes = [0xC3u8; 32];
        bytes[0] = n;
        bytes[1] = 7;
        let secret = SessionSecret::from_entropy(&bytes).unwrap();
        let new = NewSession::new(
            secret.name(),
            who.person.id.clone(),
            who.workspace.clone(),
            None,
        )
        .unwrap();
        let started = self
            .store
            .lock()
            .unwrap()
            .start_session(new, self.clock.load(SeqCst), &LIMITS)
            .unwrap();
        (secret, started)
    }

    fn signed(&self, cookie: &str) -> Result<meldframe_auth::Identity, AuthError> {
        now(self.auth.authenticate(Credential::cookie(cookie)))
    }
}

#[test]
fn a_cookie_of_a_live_session_is_the_person_in_the_workspace_of_the_session() {
    let w = world();
    let who = w.person(1);
    let (secret, _) = w.session(&who, 1);
    let id = w.signed(secret.cookie()).unwrap();
    let principal = id.principal();
    assert_eq!(principal.actor.as_str(), who.person.id.actor());
    assert_eq!(principal.workspace.as_str(), who.workspace.as_str());
    assert!(id.session().is_some());
    // Nothing printed of the session or the lookup holds the cookie value.
    let shown = format!("{:?} {:?}", id.session().unwrap(), w.lookup);
    assert!(!shown.contains(secret.cookie()), "{shown}");
}

#[test]
fn the_name_is_the_sha256_of_the_cookie_and_holds_nothing_to_send_back() {
    let w = world();
    let cookie = "any-cookie-value-0123456789012345678901234567";
    let named = w.lookup.name(cookie);
    assert_eq!(named.as_str(), sha256_hex(cookie));
    assert_ne!(named.as_str(), cookie);
    assert_eq!(named.as_str().len(), 64);
    assert_eq!(SessionName::from_ref(&named).unwrap().session_ref(), named);
    assert_eq!(w.lookup.name(cookie), named);
    assert_ne!(w.lookup.name("another"), named);
    // The secret derives the same name as the lookup does from the text the browser sends.
    let mut bytes = [9u8; 32];
    bytes[3] = 1;
    let secret = SessionSecret::from_entropy(&bytes).unwrap();
    assert_eq!(secret.name().session_ref(), w.lookup.name(secret.cookie()));
}

#[test]
fn a_cookie_that_no_session_has_is_not_a_session() {
    let w = world();
    let who = w.person(1);
    w.session(&who, 1);
    for cookie in ["", "nothing", "0123456789abcdef", &"x".repeat(5_000)] {
        assert_eq!(w.signed(cookie).err(), Some(AuthError::Unauthenticated));
    }
    // A reference that is not a name this crate writes is a session of no store of ours: not found, and a touch of it
    // does nothing.
    let alien = SessionRef::new("not-a-digest");
    assert_eq!(now(w.lookup.find(&alien)), Ok(None));
    w.lookup.touch(&alien, T0 + 1);
}

#[test]
fn the_idle_limit_ends_the_session_at_the_instant_for_the_authenticator() {
    for (offset, signed_in) in [(LIMITS.idle_ms - 1, true), (LIMITS.idle_ms, false)] {
        let w = world();
        let who = w.person(1);
        let (secret, _) = w.session(&who, 1);
        w.at(T0 + offset);
        assert_eq!(
            w.signed(secret.cookie()).is_ok(),
            signed_in,
            "offset {offset}"
        );
    }
}

#[test]
fn the_absolute_limit_ends_a_session_that_is_used_every_hour() {
    let w = world();
    let who = w.person(1);
    let (secret, _) = w.session(&who, 1);
    for hour in 1..24 {
        w.at(T0 + hour * 3_600_000);
        assert!(w.signed(secret.cookie()).is_ok(), "hour {hour}");
    }
    w.at(T0 + LIMITS.absolute_ms - 1);
    assert!(w.signed(secret.cookie()).is_ok());
    w.at(T0 + LIMITS.absolute_ms);
    assert_eq!(
        w.signed(secret.cookie()).err(),
        Some(AuthError::Unauthenticated)
    );
}

#[test]
fn use_is_written_to_the_store_at_most_once_a_minute_and_keeps_the_session_alive() {
    let w = world();
    let who = w.person(1);
    let (secret, started) = w.session(&who, 1);
    let name = started.session.name.clone();
    let seen = |w: &World| {
        let store = w.store.lock().unwrap();
        let at = w.clock.load(SeqCst);
        store
            .find_session(&name, at, &LIMITS)
            .unwrap()
            .map(|s| s.last_seen_ms)
    };
    w.at(T0 + TOUCH_EVERY_MS);
    w.signed(secret.cookie()).unwrap();
    assert_eq!(seen(&w), Some(T0 + TOUCH_EVERY_MS));
    // Inside the next minute the store is not written again.
    w.at(T0 + TOUCH_EVERY_MS + 10);
    w.signed(secret.cookie()).unwrap();
    assert_eq!(seen(&w), Some(T0 + TOUCH_EVERY_MS));
    // Seven hours of silence, then a use, then seven more: the first use made the second part possible.
    w.at(T0 + 7 * 3_600_000);
    w.signed(secret.cookie()).unwrap();
    w.at(T0 + 14 * 3_600_000);
    assert!(w.signed(secret.cookie()).is_ok());
}

#[test]
fn a_session_ended_in_the_store_is_over_for_a_new_authenticator_and_for_this_one_after_revoke() {
    let w = world();
    let who = w.person(1);
    let (secret, started) = w.session(&who, 1);
    let id = w.signed(secret.cookie()).unwrap();
    let session = id.session().unwrap().clone();
    assert!(w.auth.is_current(&session));
    // The caller ends it in the store first, then tells the authenticator.
    let ended = w
        .store
        .lock()
        .unwrap()
        .end_session(&started.session.name, T0 + 1)
        .unwrap();
    assert!(ended);
    w.auth.revoke(&session);
    assert!(!w.auth.is_current(&session));
    assert_eq!(
        w.signed(secret.cookie()).err(),
        Some(AuthError::Unauthenticated)
    );
    // An authenticator that never saw it asks the store and is told no.
    let fresh = SessionAuthenticator::new(w.lookup.clone(), Arc::new(|| T0 + 2), LIMITS);
    let got = now(fresh.authenticate(Credential::cookie(secret.cookie())));
    assert_eq!(got.err(), Some(AuthError::Unauthenticated));
}

#[test]
fn the_eleventh_session_evicts_the_oldest_and_revoking_it_ends_that_cookie_only() {
    let w = world();
    let who = w.person(1);
    let mut cookies = Vec::new();
    for n in 1..=MAX_SESSIONS_PER_PERSON as u8 {
        w.at(T0 + u64::from(n));
        let (secret, _) = w.session(&who, n);
        assert!(w.signed(secret.cookie()).is_ok());
        cookies.push(secret);
    }
    w.at(T0 + 20);
    let (eleventh, started) = w.session(&who, 11);
    assert_eq!(started.evicted, vec![cookies[0].name()]);
    for gone in &started.evicted {
        w.auth.revoke(&gone.session_ref());
    }
    assert_eq!(
        w.signed(cookies[0].cookie()).err(),
        Some(AuthError::Unauthenticated)
    );
    for kept in cookies.iter().skip(1).chain(std::iter::once(&eleventh)) {
        assert!(w.signed(kept.cookie()).is_ok());
    }
}

#[test]
fn disabling_the_person_ends_every_session_once_the_caller_revokes_what_it_names() {
    let w = world();
    let (a, b) = (w.person(1), w.person(2));
    let (ca, _) = w.session(&a, 1);
    let (cb, _) = w.session(&b, 2);
    assert!(w.signed(ca.cookie()).is_ok() && w.signed(cb.cookie()).is_ok());
    w.at(T0 + 10);
    let done = w
        .store
        .lock()
        .unwrap()
        .disable(&a.person.id, T0 + 10)
        .unwrap();
    assert_eq!(done.sessions, vec![ca.name()]);
    for name in &done.sessions {
        w.auth.revoke(&name.session_ref());
    }
    assert_eq!(
        w.signed(ca.cookie()).err(),
        Some(AuthError::Unauthenticated)
    );
    assert!(w.signed(cb.cookie()).is_ok());
}

#[test]
fn a_clock_the_store_cannot_keep_is_unavailable_and_the_reason_holds_no_cookie() {
    let w = world();
    let who = w.person(1);
    let (secret, _) = w.session(&who, 1);
    w.at(u64::MAX);
    let got = w.signed(secret.cookie());
    let Err(AuthError::Unavailable(why)) = got else {
        panic!("expected unavailable, got {got:?}");
    };
    assert!(!why.contains(secret.cookie()), "{why}");
    // The session itself is untouched: back at a sound time it is found again.
    w.at(T0 + 1);
    assert!(w.signed(secret.cookie()).is_ok());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_poisoned_store_lock_is_unavailable_and_never_a_session() {
    let w = world();
    let who = w.person(1);
    let (secret, _) = w.session(&who, 1);
    let store = w.store.clone();
    let _ = std::thread::spawn(move || {
        let _held = store.lock().unwrap();
        panic!("a panic while the store is held");
    })
    .join();
    let got = w.signed(secret.cookie());
    assert!(matches!(got, Err(AuthError::Unavailable(_))), "{got:?}");
    // A touch on a poisoned store is dropped without a panic.
    w.lookup.touch(&secret.name().session_ref(), T0 + 5);
}
