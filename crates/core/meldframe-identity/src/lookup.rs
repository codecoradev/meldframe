//! The `SessionLookup` of `meldframe-auth` over an [`IdentityStore`]: what the cookie authenticator asks, answered from
//! the rows of the store.

use std::sync::{Arc, Mutex};

use meldframe_auth::{LookupFuture, SessionLimits, SessionLookup, SessionRef, WallClock};

use crate::{IdentityStore, SessionName};

/// The sessions of a store as the cookie authenticator reads them. The store is shared (the routes that begin and end
/// sessions hold the same `Arc`), the clock is the authenticator's own and the limits are the ones it was given, so the
/// row and the index judge a session by one rule ([`SessionLimits::live`]).
///
/// The lookup holds the store's lock only for the length of one call and never across an await point: every method
/// of the store is synchronous. A store that cannot answer, or a lock a panic poisoned, is an `Err` with a reason for
/// the log, which the authenticator reads as "not signed in" and never as a session; no reason holds a cookie value.
pub struct IdentitySessions<S> {
    store: Arc<Mutex<S>>,
    clock: WallClock,
    limits: SessionLimits,
}

impl<S: IdentityStore + Send> IdentitySessions<S> {
    /// A lookup over `store`, reading the time from `clock` and judging by `limits`.
    pub fn new(store: Arc<Mutex<S>>, clock: WallClock, limits: SessionLimits) -> Self {
        Self {
            store,
            clock,
            limits,
        }
    }

    fn found(&self, session: &SessionRef) -> Result<Option<meldframe_auth::SessionRecord>, String> {
        // A reference that is not the shape this crate writes is a session of no store of ours.
        let Ok(name) = SessionName::from_ref(session) else {
            return Ok(None);
        };
        let now = (self.clock)();
        let store = self
            .store
            .lock()
            .map_err(|_| "the identity store lock is poisoned".to_owned())?;
        store
            .find_session(&name, now, &self.limits)
            .map(|found| found.map(|s| s.record()))
            .map_err(|e| e.to_string())
    }
}

impl<S: IdentityStore + Send> SessionLookup for IdentitySessions<S> {
    fn name(&self, cookie: &str) -> SessionRef {
        SessionName::of(cookie).session_ref()
    }

    fn find<'a>(&'a self, session: &'a SessionRef) -> LookupFuture<'a> {
        let answer = self.found(session);
        Box::pin(std::future::ready(answer))
    }

    fn touch(&self, session: &SessionRef, at_ms: u64) {
        let Ok(name) = SessionName::from_ref(session) else {
            return;
        };
        // An error is the store's to retry or to lose (the trait says so): the time in the index is what judges.
        if let Ok(mut store) = self.store.lock() {
            let _ = store.touch_session(&name, at_ms, &self.limits);
        }
    }
}

impl<S> std::fmt::Debug for IdentitySessions<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentitySessions")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}
