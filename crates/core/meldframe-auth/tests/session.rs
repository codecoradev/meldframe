//! The cookie authenticator and the revocation bus (ADR-0022, slice 3b), at their seam: a test `SessionLookup`, a clock
//! the test moves and futures driven by hand. Every case is a way a session could outlive its end.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{
    AuthError, Authenticator, Credential, Identity, LookupFuture, MAX_INDEXED, RevocationBus,
    Revoked, SessionAuthenticator, SessionLimits, SessionLookup, SessionRecord, SessionRef,
    TOUCH_EVERY_MS,
};
use meldframe_principal::{ClientKind, Kind};
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

const SID: &str = "sid-alpha-0123456789";
const LIMITS: SessionLimits = SessionLimits {
    idle_ms: 1_000,
    absolute_ms: 10_000,
};

/// Drives a future by hand: `None` when it is not ready.
fn poll<F: Future>(f: &mut std::pin::Pin<&mut F>) -> Option<F::Output> {
    match f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => Some(v),
        Poll::Pending => None,
    }
}

fn now<F: Future>(f: F) -> F::Output {
    poll(&mut std::pin::pin!(f)).expect("the future was not ready")
}

/// A store over a map: what is in `rows` is a session that has not ended. `find` waits while `gate` is closed.
#[derive(Default)]
struct Rows {
    rows: Mutex<HashMap<SessionRef, SessionRecord>>,
    asked: AtomicU64,
    touches: Mutex<Vec<u64>>,
    closed: Arc<AtomicBool>,
}

impl Rows {
    fn with(cookie: &str, record: SessionRecord) -> Arc<Rows> {
        let rows = Rows::default();
        rows.add(cookie, record);
        Arc::new(rows)
    }
    fn add(&self, cookie: &str, record: SessionRecord) {
        self.rows.lock().unwrap().insert(self.name(cookie), record);
    }
    fn end(&self, cookie: &str) {
        self.rows.lock().unwrap().remove(&self.name(cookie));
    }
}

impl SessionLookup for Rows {
    fn name(&self, cookie: &str) -> SessionRef {
        SessionRef::new(format!("h:{cookie}"))
    }
    fn find<'a>(&'a self, session: &'a SessionRef) -> LookupFuture<'a> {
        self.asked.fetch_add(1, SeqCst);
        let found = self.rows.lock().unwrap().get(session).cloned();
        let closed = self.closed.clone();
        Box::pin(async move {
            // Pending until opened: a store that is slow to answer.
            std::future::poll_fn(|_| {
                if closed.load(SeqCst) {
                    Poll::Pending
                } else {
                    Poll::Ready(())
                }
            })
            .await;
            Ok(found)
        })
    }
    fn touch(&self, _: &SessionRef, at_ms: u64) {
        self.touches.lock().unwrap().push(at_ms);
    }
}

fn person(ws: &str, actor: &str, created: u64, last_seen: u64) -> SessionRecord {
    SessionRecord::new(ws, actor, created, last_seen)
}

struct World {
    rows: Arc<Rows>,
    auth: SessionAuthenticator<Arc<Rows>>,
    clock: Arc<AtomicU64>,
}

fn world_with(rows: Arc<Rows>, limits: SessionLimits, at: u64) -> World {
    let clock = Arc::new(AtomicU64::new(at));
    let c = clock.clone();
    let auth = SessionAuthenticator::new(rows.clone(), Arc::new(move || c.load(SeqCst)), limits);
    World { rows, auth, clock }
}

fn world() -> World {
    world_with(
        Rows::with(SID, person("ws_1", "person:per_a", 0, 0)),
        LIMITS,
        0,
    )
}

fn sign_in(w: &World, cookie: &str) -> Result<Identity, AuthError> {
    now(w.auth.authenticate(Credential::cookie(cookie)))
}

fn at(w: &World, ms: u64) {
    w.clock.store(ms, SeqCst);
}

#[test]
fn a_known_cookie_is_a_person_of_the_web_with_the_workspace_of_its_session() {
    let w = world();
    let id = sign_in(&w, SID).unwrap();
    let who = id.principal();
    assert_eq!(who.kind(), Kind::Person);
    assert!(who.as_person().is_some());
    assert_eq!(
        (who.workspace.as_str(), who.actor.as_str()),
        ("ws_1", "person:per_a")
    );
    assert_eq!(who.client_kind(), ClientKind::Web);
    assert!(id.session().is_some());
    assert_eq!(id.expires_at_ms(), None);
    let named = format!("{:?}", id.session().unwrap());
    assert!(!named.contains(SID), "{named}");
}

#[test]
fn no_other_credential_is_a_session_and_the_store_is_not_asked_about_it() {
    let w = world();
    for c in [
        Credential::bearer(SID),
        Credential::bearer("tok-one-1-abcdefgh"),
    ] {
        assert_eq!(now(w.auth.authenticate(c)), Err(AuthError::Unauthenticated));
    }
    assert_eq!(
        sign_in(&w, "sid-unknown-0123456789"),
        Err(AuthError::Unauthenticated)
    );
    // Only the cookie that was not a bearer reached the store.
    assert_eq!(w.rows.asked.load(SeqCst), 1);
}

#[test]
fn a_store_that_cannot_answer_is_unavailable_and_never_a_session() {
    struct Down;
    impl SessionLookup for Down {
        fn name(&self, c: &str) -> SessionRef {
            SessionRef::new(c)
        }
        fn find<'a>(&'a self, _: &'a SessionRef) -> LookupFuture<'a> {
            Box::pin(async { Err("the database is not reachable".to_owned()) })
        }
        fn touch(&self, _: &SessionRef, _: u64) {}
    }
    let auth = SessionAuthenticator::new(Down, Arc::new(|| 0), LIMITS);
    let got = now(auth.authenticate(Credential::cookie(SID)));
    assert_eq!(
        got,
        Err(AuthError::Unavailable(
            "the database is not reachable".into()
        ))
    );
}

/// A row that is not understood grants nothing: not an agent's actor on a person's session, not a hidden character,
/// not an empty or a hidden workspace.
#[test]
fn a_record_that_is_not_a_persons_is_refused_and_never_indexed() {
    for (ws, actor) in [
        ("ws_1", "agent:gr_x"),
        ("ws_1", "per_a"),
        ("ws_1", "person:per_\u{202e}a"),
        ("ws_1", "person:"),
        ("", "person:per_a"),
        ("ws_\u{200b}1", "person:per_a"),
    ] {
        let w = world_with(Rows::with(SID, person(ws, actor, 0, 0)), LIMITS, 0);
        let got = sign_in(&w, SID);
        assert!(
            matches!(got, Err(AuthError::Unavailable(_))),
            "{ws:?} {actor:?}: {got:?}"
        );
        let r = w.rows.rows.lock().unwrap().len();
        assert_eq!(r, 1);
        assert!(!w.auth.is_current(&w.rows.name(SID)), "{ws:?} {actor:?}");
    }
}

#[test]
fn a_session_is_asked_of_the_store_once_and_then_served_from_the_index() {
    let w = world();
    for t in [0, 100, 200] {
        at(&w, t);
        sign_in(&w, SID).unwrap();
    }
    assert_eq!(w.rows.asked.load(SeqCst), 1);
}

#[test]
fn a_revoked_session_is_over_for_the_next_request_and_for_every_check() {
    let w = world();
    let id = sign_in(&w, SID).unwrap();
    let session = id.session().unwrap().clone();
    assert!(w.auth.is_current(&session));
    w.rows.end(SID);
    w.auth.revoke(&session);
    assert!(!w.auth.is_current(&session));
    assert_eq!(sign_in(&w, SID), Err(AuthError::Unauthenticated));
}

/// A request that is waiting for the store when the session is revoked must not bring it back: the store may have
/// answered before the end was written.
#[test]
fn a_revocation_while_the_store_is_asked_is_not_undone_by_its_answer() {
    let w = world();
    w.rows.closed.store(true, SeqCst);
    let mut ask = std::pin::pin!(w.auth.authenticate(Credential::cookie(SID)));
    assert!(poll(&mut ask).is_none(), "the store was to be slow");
    let session = w.rows.name(SID);
    w.auth.revoke(&session);
    w.rows.closed.store(false, SeqCst);
    assert_eq!(poll(&mut ask).unwrap(), Err(AuthError::Unauthenticated));
    assert!(!w.auth.is_current(&session), "the answer was indexed");
}

/// When so many sessions were revoked while the store was asked that the bus cannot say whether this one was among
/// them, the answer is to ask again, never to admit.
#[test]
fn a_burst_of_revocations_while_the_store_is_asked_admits_nothing() {
    let w = world();
    w.rows.closed.store(true, SeqCst);
    let mut ask = std::pin::pin!(w.auth.authenticate(Credential::cookie(SID)));
    assert!(poll(&mut ask).is_none());
    for n in 0..=RevocationBus::WINDOW {
        w.auth.revoke(&SessionRef::new(format!("other-{n}")));
    }
    w.rows.closed.store(false, SeqCst);
    assert!(matches!(
        poll(&mut ask).unwrap(),
        Err(AuthError::Unavailable(_))
    ));
    assert!(!w.auth.is_current(&w.rows.name(SID)));
}

#[test]
fn the_idle_limit_is_restarted_by_a_request_and_by_a_clients_frame_and_by_nothing_else() {
    let w = world();
    let id = sign_in(&w, SID).unwrap();
    let s = id.session().unwrap().clone();
    // Asking is not using: any number of checks at 900 leave the session where it was, and it is over at 1,000.
    at(&w, 900);
    for _ in 0..3 {
        assert!(w.auth.is_current(&s));
    }
    at(&w, 1_000);
    assert!(
        !w.auth.is_current(&s),
        "the idle limit is reached, not exceeded"
    );
    // The same, restarted by a frame of the client at 900.
    let w = world();
    let id = sign_in(&w, SID).unwrap();
    let s = id.session().unwrap().clone();
    at(&w, 900);
    w.auth.active(&s);
    at(&w, 1_800);
    assert!(w.auth.is_current(&s));
    at(&w, 1_900);
    assert!(!w.auth.is_current(&s));
    // And by an authenticated request.
    let w = world();
    sign_in(&w, SID).unwrap();
    at(&w, 900);
    sign_in(&w, SID).unwrap();
    at(&w, 1_800);
    assert!(w.auth.is_current(&w.rows.name(SID)));
}

/// An over session is not brought back by the frame that finds it over: its last use is not moved.
#[test]
fn a_frame_after_the_limit_does_not_revive_the_session() {
    let w = world();
    let id = sign_in(&w, SID).unwrap();
    let s = id.session().unwrap().clone();
    at(&w, 1_100);
    w.auth.active(&s);
    assert!(!w.auth.is_current(&s));
    at(&w, 1_150);
    assert!(!w.auth.is_current(&s));
    assert_eq!(sign_in(&w, SID), Err(AuthError::Unauthenticated));
}

#[test]
fn the_absolute_limit_ends_a_session_that_is_never_idle() {
    let w = world();
    let id = sign_in(&w, SID).unwrap();
    let s = id.session().unwrap().clone();
    for t in (900..10_000).step_by(900) {
        at(&w, t);
        w.auth.active(&s);
        assert!(w.auth.is_current(&s), "{t}");
    }
    at(&w, 10_000);
    w.auth.active(&s);
    assert!(!w.auth.is_current(&s));
    assert_eq!(sign_in(&w, SID), Err(AuthError::Unauthenticated));
}

/// A session the store knows that is already over its limits, or whose times are in the future by more than the
/// leeway of two clocks, is no session: a corrupt row must not keep one alive for ever.
#[test]
fn a_record_over_its_limits_or_from_the_future_is_no_session() {
    for (created, last_seen) in [
        (0, 0),
        (0, 5_000),
        (5_000, 5_000),
        (200_000, 200_000),
        (0, 200_000),
    ] {
        let record = person("ws_1", "person:per_a", created, last_seen);
        let w = world_with(Rows::with(SID, record), LIMITS, 5_000 + 1_000);
        let got = sign_in(&w, SID);
        // (0, 5_000) is idle for 1,000 at 6,000; (5_000, 5_000) is idle for 1,000; the rest are far ahead or old.
        assert_eq!(
            got,
            Err(AuthError::Unauthenticated),
            "{created} {last_seen}"
        );
    }
    // Inside the leeway a time a little ahead is a clock that differs.
    let record = person("ws_1", "person:per_a", 0, 6_000 + 59_000);
    let w = world_with(Rows::with(SID, record), LIMITS, 6_000);
    assert!(sign_in(&w, SID).is_ok());
}

#[test]
fn the_store_is_told_of_a_use_at_most_once_a_minute() {
    let limits = SessionLimits {
        idle_ms: 10 * TOUCH_EVERY_MS,
        absolute_ms: 100 * TOUCH_EVERY_MS,
    };
    let w = world_with(
        Rows::with(SID, person("ws_1", "person:per_a", 0, 0)),
        limits,
        0,
    );
    let id = sign_in(&w, SID).unwrap();
    let s = id.session().unwrap().clone();
    for t in [10_000, 30_000, 59_999] {
        at(&w, t);
        w.auth.active(&s);
    }
    assert!(w.rows.touches.lock().unwrap().is_empty());
    for t in [60_000, 61_000, 119_999] {
        at(&w, t);
        w.auth.active(&s);
    }
    at(&w, 120_000);
    sign_in(&w, SID).unwrap();
    assert_eq!(*w.rows.touches.lock().unwrap(), [60_000, 120_000]);
}

#[test]
fn the_index_is_bounded_and_a_full_one_admits_nobody() {
    let rows = Arc::new(Rows::default());
    let limits = SessionLimits {
        idle_ms: u64::MAX,
        absolute_ms: u64::MAX,
    };
    for n in 0..=MAX_INDEXED {
        rows.add(
            &format!("sid-{n:016}"),
            person("ws_1", "person:per_a", 0, 0),
        );
    }
    let w = world_with(rows, limits, 0);
    for n in 0..MAX_INDEXED {
        sign_in(&w, &format!("sid-{n:016}")).unwrap();
    }
    let last = sign_in(&w, &format!("sid-{MAX_INDEXED:016}"));
    assert!(matches!(last, Err(AuthError::Unavailable(_))), "{last:?}");
    // One that is in the index is still served.
    sign_in(&w, "sid-0000000000000000").unwrap();
}

#[test]
fn the_default_of_an_authenticator_that_says_nothing_of_sessions_is_that_none_is_current() {
    struct Silent;
    impl Authenticator for Silent {
        fn authenticate<'a>(&'a self, _: Credential<'a>) -> meldframe_auth::AuthFuture<'a> {
            Box::pin(async { Err(AuthError::Unauthenticated) })
        }
    }
    let s = SessionRef::new("anything");
    assert!(!Silent.is_current(&s));
    assert!(Silent.revocations().is_none());
    Silent.active(&s);
}

#[test]
fn the_bus_says_yes_for_a_session_revoked_since_and_no_for_others() {
    let bus = RevocationBus::new();
    let (a, b) = (SessionRef::new("a"), SessionRef::new("b"));
    assert_eq!(bus.epoch(), 0);
    assert_eq!(bus.since(0, &a), Revoked::No);
    bus.publish(a.clone());
    assert_eq!(bus.epoch(), 1);
    assert_eq!(bus.since(0, &a), Revoked::Yes);
    assert_eq!(bus.since(0, &b), Revoked::No);
    // Seen after the revocation: nothing since.
    assert_eq!(bus.since(1, &a), Revoked::No);
    bus.publish(b.clone());
    assert_eq!(bus.since(1, &a), Revoked::No);
    assert_eq!(bus.since(1, &b), Revoked::Yes);
    assert_eq!(bus.since(0, &a), Revoked::Yes);
}

/// A window that no longer covers every revocation since an epoch cannot say a session was not revoked: it says it does
/// not know, and a revoked session whose name was pushed out is not reported as safe.
#[test]
fn a_window_that_has_lost_a_revocation_says_unknown_and_never_no() {
    let bus = RevocationBus::new();
    let gone = SessionRef::new("gone");
    bus.publish(gone.clone());
    for n in 0..RevocationBus::WINDOW {
        bus.publish(SessionRef::new(format!("n{n}")));
    }
    // `gone` was published at epoch 1 and has left the window; a reader at epoch 0 cannot be told.
    assert_eq!(bus.since(0, &gone), Revoked::Unknown);
    assert_eq!(bus.since(0, &SessionRef::new("other")), Revoked::Unknown);
    // A reader that looked after it is covered again.
    assert_eq!(bus.since(1, &gone), Revoked::No);
    assert_eq!(bus.since(bus.epoch(), &gone), Revoked::No);
}

#[test]
fn an_identity_carries_a_session_and_an_expiry_only_when_it_was_given_them() {
    let p = meldframe_principal::Principal::new("ws_1", "agent:a");
    assert_eq!(Identity::new(p.clone()).session(), None);
    assert_eq!(Identity::new(p.clone()).expires_at_ms(), None);
    let id = Identity::new(p)
        .with_session(SessionRef::new("s"))
        .with_expiry(7);
    assert_eq!(id.session(), Some(&SessionRef::new("s")));
    assert_eq!(id.expires_at_ms(), Some(7));
    assert_eq!(id.principal().kind(), Kind::Agent);
}

/// A server has one bus for its sockets to read: an authenticator told to use it announces its revocations there, so the
/// end of a sign-in session and the end of an agent's grant (`LiveGrants`) reach the same sockets.
#[test]
fn an_authenticator_on_a_shared_bus_announces_there_and_on_no_bus_of_its_own() {
    let shared = Arc::new(RevocationBus::new());
    let rows = Rows::with(SID, person("ws_1", "person:per_a", 0, 0));
    let clock = Arc::new(AtomicU64::new(0));
    let auth =
        SessionAuthenticator::new(rows.clone(), Arc::new(move || clock.load(SeqCst)), LIMITS)
            .on_bus(shared.clone());
    let session = rows.name(SID);
    let before = shared.epoch();
    auth.revoke(&session);
    assert_eq!(shared.since(before, &session), Revoked::Yes);
    assert!(std::ptr::eq(
        auth.revocations().unwrap(),
        Arc::as_ptr(&shared)
    ));
}
