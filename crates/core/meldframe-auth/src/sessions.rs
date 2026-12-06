//! The authenticator of the sign-in cookie, and the one place that makes a person (ADR-0022, slice 3b).
//!
//! [`SessionAuthenticator`] turns a [`Credential::Cookie`] into an identity whose principal is a [`Kind::Person`], the
//! only place that calls [`Principal::__mint_person`]: the kind is the kind of credential, and only a session that a
//! [`SessionLookup`] vouched for and that is inside its limits is one. It keeps the sessions it vouched for in an index
//! of its own, so a request or a frame costs no store read, and that index is the authority on whether a session is
//! still current ([`Authenticator::is_current`]): [`SessionAuthenticator::revoke`] removes a session from it and
//! announces that on the revocation bus, and a session that reaches a limit is removed when it is next asked about.
//! The index assumes one server process (ADR-0022). A bearer token is not a credential here: an agent's token is
//! the business of the agents' authenticator, and a server that takes both asks each in turn.

use crate::{
    AuthError, AuthFuture, Authenticator, Credential, Identity, RevocationBus, Revoked,
    SessionLimits, SessionLookup, SessionRef,
};
use meldframe_principal::{ClientKind, Principal};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The wall clock, in milliseconds since the Unix epoch. The rate limiter's clock is monotonic and is not this one;
/// a session is judged by wall time, and a test moves it.
pub type WallClock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// The most a session's last use is written to the store: once in this many milliseconds.
pub const TOUCH_EVERY_MS: u64 = 60_000;

/// The most sessions the index holds; one more is `unavailable` and nothing is indexed. The store limits a person
/// to 10 sessions and a server to a few dozen people, so a server that reaches this is not well.
pub const MAX_INDEXED: usize = 4096;

struct Entry {
    workspace: String,
    actor: String,
    created_ms: u64,
    last_seen_ms: u64,
    /// The last time the store was told the session was used.
    written_ms: u64,
}

impl Entry {
    /// A request or frame of the client at `now`: the session was used. True when the store is due a write.
    fn used(&mut self, now: u64) -> bool {
        self.last_seen_ms = self.last_seen_ms.max(now);
        let due = now.saturating_sub(self.written_ms) >= TOUCH_EVERY_MS;
        if due {
            self.written_ms = now;
        }
        due
    }
}

/// What the index says of a session at an instant: alive (with its identity when it was asked for, and whether the
/// store is due a write of its use), over its limits, or not there.
enum Seen {
    Live(Option<Identity>, bool),
    Over,
    Absent,
}

/// See the module documentation.
pub struct SessionAuthenticator<L> {
    lookup: L,
    clock: WallClock,
    limits: SessionLimits,
    bus: Arc<RevocationBus>,
    index: Mutex<HashMap<SessionRef, Entry>>,
}

impl<L> std::fmt::Debug for SessionAuthenticator<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionAuthenticator")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// A record the store gave is a person's session only if it names a workspace and a `person:` actor of sound text:
/// a row that is not understood grants nothing.
fn sound(workspace: &str, actor: &str) -> bool {
    let named = actor
        .strip_prefix(meldframe_text::PERSON_PREFIX)
        .is_some_and(|id| !id.is_empty());
    named
        && meldframe_text::actor(actor).is_ok()
        && meldframe_text::workspace_name(workspace).is_ok()
}

impl<L: SessionLookup> SessionAuthenticator<L> {
    pub fn new(lookup: L, clock: WallClock, limits: SessionLimits) -> Self {
        SessionAuthenticator {
            lookup,
            clock,
            limits,
            bus: Arc::new(RevocationBus::new()),
            index: Mutex::default(),
        }
    }

    fn index(&self) -> MutexGuard<'_, HashMap<SessionRef, Entry>> {
        // Nothing here leaves an entry half made: a panic elsewhere while it was held is no reason to refuse everyone.
        self.index.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same authenticator announcing revoked sessions on `bus` instead of a bus of its own: the one bus a server's
    /// sockets read, which also carries the end of an agent's grant ([`crate::LiveGrants`]). Call it before the first
    /// request.
    pub fn on_bus(mut self, bus: Arc<RevocationBus>) -> Self {
        self.bus = bus;
        self
    }

    /// End a session for every later check: it leaves the index and its name goes on the bus, which its open sockets
    /// read. The caller has ended it in the store first, because a session the store still vouches for would be
    /// found again by the next request. Both steps are taken under the lock of the index, so a request that is being
    /// admitted at the same moment either sees the revocation or is removed by it.
    pub fn revoke(&self, session: &SessionRef) {
        let mut index = self.index();
        index.remove(session);
        self.bus.publish(session.clone());
    }

    fn identity(session: &SessionRef, e: &Entry) -> Identity {
        let person = Principal::__mint_person(e.workspace.as_str(), e.actor.as_str());
        Identity::new(person.with_client_kind(ClientKind::Web)).with_session(session.clone())
    }

    /// Whether the session is in the index and inside its limits at `now`; one that is over is removed. A call that
    /// `uses` it counts as use of the session, and one that `mints` gets its identity.
    fn look(&self, session: &SessionRef, now: u64, uses: bool, mints: bool) -> Seen {
        let mut index = self.index();
        let Some(e) = index.get_mut(session) else {
            return Seen::Absent;
        };
        if !self.limits.live(now, e.created_ms, e.last_seen_ms) {
            index.remove(session);
            return Seen::Over;
        }
        let due = uses && e.used(now);
        Seen::Live(mints.then(|| Self::identity(session, e)), due)
    }

    /// Admit a record the store gave: refused when a revocation was published while the store was being asked
    /// (`epoch` is the bus's before the question), and when the index is full.
    fn admit(
        &self,
        session: &SessionRef,
        epoch: u64,
        record: crate::SessionRecord,
        now: u64,
    ) -> Result<(Identity, bool), AuthError> {
        let mut index = self.index();
        match self.bus.since(epoch, session) {
            Revoked::No => {}
            Revoked::Yes => return Err(AuthError::Unauthenticated),
            Revoked::Unknown => {
                return Err(AuthError::Unavailable(
                    "sessions were revoked while the store was asked, ask again".into(),
                ));
            }
        }
        index.retain(|_, e| self.limits.live(now, e.created_ms, e.last_seen_ms));
        if index.len() >= MAX_INDEXED {
            return Err(AuthError::Unavailable("too many sessions are open".into()));
        }
        let mut entry = Entry {
            workspace: record.workspace,
            actor: record.actor,
            created_ms: record.created_ms,
            last_seen_ms: record.last_seen_ms,
            written_ms: record.last_seen_ms,
        };
        let due = entry.used(now);
        let identity = Self::identity(session, &entry);
        index.insert(session.clone(), entry);
        Ok((identity, due))
    }

    async fn resolve(&self, cookie: &str) -> Result<Identity, AuthError> {
        let session = self.lookup.name(cookie);
        let now = (self.clock)();
        let (identity, due, now) = match self.look(&session, now, true, true) {
            Seen::Live(Some(identity), due) => (identity, due, now),
            Seen::Live(None, _) | Seen::Over => return Err(AuthError::Unauthenticated),
            Seen::Absent => {
                let epoch = self.bus.epoch();
                let found = self.lookup.find(&session).await;
                let record = found.map_err(AuthError::Unavailable)?;
                let record = record.ok_or(AuthError::Unauthenticated)?;
                let now = (self.clock)();
                if !self
                    .limits
                    .live(now, record.created_ms, record.last_seen_ms)
                {
                    return Err(AuthError::Unauthenticated);
                }
                if !sound(&record.workspace, &record.actor) {
                    return Err(AuthError::Unavailable(
                        "the store gave a session that is not a person's".into(),
                    ));
                }
                let (identity, due) = self.admit(&session, epoch, record, now)?;
                (identity, due, now)
            }
        };
        if due {
            self.lookup.touch(&session, now);
        }
        Ok(identity)
    }
}

impl<L: SessionLookup> Authenticator for SessionAuthenticator<L> {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(async move {
            match credential.as_cookie() {
                Some(cookie) => self.resolve(cookie).await,
                None => Err(AuthError::Unauthenticated),
            }
        })
    }

    fn is_current(&self, session: &SessionRef) -> bool {
        matches!(
            self.look(session, (self.clock)(), false, false),
            Seen::Live(..)
        )
    }

    fn active(&self, session: &SessionRef) {
        let now = (self.clock)();
        if let Seen::Live(_, true) = self.look(session, now, true, false) {
            self.lookup.touch(session, now);
        }
    }

    fn revocations(&self) -> Option<&RevocationBus> {
        Some(&self.bus)
    }
}
