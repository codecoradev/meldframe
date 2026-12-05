//! A sign-in session as the seam sees it: the name a socket binds to, the record a store answers with, the limits it
//! lives under and the lookup a store implements (ADR-0022, slice 3b).
//!
//! The store behind a lookup is `meldframe-identity` (slice 7); this crate holds no row and reads no clock. A session
//! is named by [`SessionRef`], which the lookup derives from the cookie value (the identity crate makes it the
//! SHA-256 of the id, so the table never holds a cookie), and nothing but the lookup ever sees the cookie value
//! again: the index of [`crate::SessionAuthenticator`], the revocation bus and every socket hold the name only.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// The name of one sign-in session: what a socket holds to ask whether its session is still current, and what the
/// revocation bus carries. Cheap to clone, compared by its text. It is not the cookie value and must never be
/// made from it (the lookup hashes the id), so `Debug` shows nothing of it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SessionRef(Arc<str>);

impl SessionRef {
    /// The session named `name`, as the lookup that derived it says.
    pub fn new(name: impl AsRef<str>) -> Self {
        SessionRef(Arc::from(name.as_ref()))
    }

    /// The name as text: the store reads it to find the row (the identity crate makes it the SHA-256 of the cookie
    /// value, so it holds nothing that could be sent back as a cookie). `Debug` still shows nothing, so a log line
    /// that prints a reference leaks no name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionRef(<redacted>)")
    }
}

/// What a store knows of a session that has not ended: whose it is and when it began and was last used (milliseconds
/// since the Unix epoch). A session that ended is `None` from the lookup, so a record is never one that was ended.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SessionRecord {
    /// The workspace of the person; the principal's workspace comes only from here (ADR-0006).
    pub workspace: String,
    /// `person:<person id>` (ADR-0022): never an email, never the provider's subject.
    pub actor: String,
    pub created_ms: u64,
    pub last_seen_ms: u64,
}

impl SessionRecord {
    pub fn new(
        workspace: impl Into<String>,
        actor: impl Into<String>,
        created_ms: u64,
        last_seen_ms: u64,
    ) -> Self {
        SessionRecord {
            workspace: workspace.into(),
            actor: actor.into(),
            created_ms,
            last_seen_ms,
        }
    }
}

/// How long a session lives: it ends when it has been unused for `idle_ms` and when it is `absolute_ms` old, whatever
/// is done with it. The defaults are the working defaults of ADR-0022 (8 hours idle, 24 hours absolute), the owner's
/// to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionLimits {
    pub idle_ms: u64,
    pub absolute_ms: u64,
}

impl Default for SessionLimits {
    fn default() -> Self {
        SessionLimits {
            idle_ms: 8 * 3_600_000,
            absolute_ms: 24 * 3_600_000,
        }
    }
}

impl SessionLimits {
    /// How far ahead of the clock a time on a record may be: the leeway of ADR-0022 for the clocks of two machines.
    pub const SKEW_MS: u64 = 60_000;

    /// Whether a session begun at `created` and last used at `last_seen` is alive at `now`. A time that is further
    /// ahead of the clock than [`SessionLimits::SKEW_MS`] is no proof of life (a corrupt row or a clock that went
    /// back must not keep a session for ever), and the two limits are `>=`: a session is over at the instant its
    /// limit is reached. The rule is judged again at every look, not only at admission, so a clock that steps back
    /// by more than the leeway ends every session in the index until the time catches up: that fails closed, and is
    /// accepted (a step of that size is a fault of the host, and a person signs in again).
    ///
    /// Public so that the store (`meldframe-identity`) counts a person's live sessions and answers a lookup by the
    /// same rule the authenticator judges them by: there is one reading of the limits.
    pub fn live(&self, now: u64, created: u64, last_seen: u64) -> bool {
        let ahead = now.saturating_add(Self::SKEW_MS);
        created <= ahead
            && last_seen <= ahead
            && now.saturating_sub(created) < self.absolute_ms
            && now.saturating_sub(last_seen) < self.idle_ms
    }
}

/// The answer of [`SessionLookup::find`]: a boxed future, as [`crate::AuthFuture`] is. `Err` is the reason for the
/// log when the store cannot answer; it never holds a cookie value.
pub type LookupFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<SessionRecord>, String>> + Send + 'a>>;

/// The store of sign-in sessions as [`crate::SessionAuthenticator`] needs it. `meldframe-identity` implements it over
/// its `IdentityStore`; a test implements it over a map.
pub trait SessionLookup: Send + Sync {
    /// The name of the session whose cookie value is `cookie`: pure, never fails and never keeps the value (the
    /// identity crate returns its SHA-256, which is also the key of the row).
    fn name(&self, cookie: &str) -> SessionRef;

    /// The record of the session, or `None` when there is none or it has ended. The lookup does the work of the
    /// store (a database read); the authenticator keeps what it returns in its index, so this runs on a request
    /// that finds no live session in memory.
    fn find<'a>(&'a self, session: &'a SessionRef) -> LookupFuture<'a>;

    /// Write `at_ms` as the time the session was last used. The authenticator calls it at most once a minute for a
    /// session; it must not block (queue the write), and an error is the store's to retry or to lose, because the
    /// time in memory is what the session is judged by. A revocation can land between the authenticator's look at its
    /// index and its call, so the store must ignore a touch for a session that has ended (never bring it back).
    fn touch(&self, session: &SessionRef, at_ms: u64);
}

/// A store shared between the authenticator and the routes that end sessions is a lookup too.
impl<T: SessionLookup + ?Sized> SessionLookup for std::sync::Arc<T> {
    fn name(&self, cookie: &str) -> SessionRef {
        (**self).name(cookie)
    }
    fn find<'a>(&'a self, session: &'a SessionRef) -> LookupFuture<'a> {
        (**self).find(session)
    }
    fn touch(&self, session: &SessionRef, at_ms: u64) {
        (**self).touch(session, at_ms);
    }
}
