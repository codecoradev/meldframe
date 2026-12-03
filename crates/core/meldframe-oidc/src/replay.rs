//! The replay set of back-channel logout tokens (ADR-0022): a `jti` is accepted once.
//!
//! A pure, bounded structure with the clock handed in: it reads no time of its own and holds no lock, so the caller
//! (one server process; a store of its own is a later adapter of the same rules) serialises the calls. It is **in memory
//! only**: a restart forgets it, so a token delivered twice across a restart inside its 240 seconds is taken twice
//! (ending the same sessions again, which ends nothing new). Where it lives, and whether a store backs it, is slice 12's.
//!
//! The one way in is [`ReplaySet::accept`], which **consumes** a [`LogoutToken`] (so, from outside this crate, only a
//! token whose signature and claims were checked can fill the set; the crate's own unit tests fill it with raw ids from
//! a `cfg(test)` module that is not part of the library) and answers an [`AcceptedLogout`]: the subject and the session
//! id are readable on that value alone, never on the token, so **through this module** no caller ends a session on a
//! token whose `jti` nothing remembered. That is a property of this module and not of the crate: [`crate::verify`] is
//! public, and a caller that builds [`crate::Accept::logout_token`] can read the `sub` and `sid` of a logout-typed token
//! without a set. Slice 12 closes that with a scan test, like `tests/signed_scan.rs`, that forbids `Accept::logout_token`
//! outside this crate and the one caller of the logout route. The rules:
//!
//! - **Kept until `exp` plus the leeway.** That is the moment [`crate::verify`] starts refusing the token as expired, so
//!   a `jti` is remembered for exactly as long as its token could still be read, and no longer.
//! - **Bounded.** At most [`MAX_REPLAY_ENTRIES`] live entries. Only an entry whose time has passed is ever removed, and
//!   only to make room or to count: **a live entry is never evicted for a new one.** A full set refuses
//!   ([`ReplayError::Full`]), so a flood cannot push a `jti` out and let its token in again.
//! - **A replay lengthens, never shortens.** The same `jti` on a token that lives longer is refused and is then kept for
//!   the longer life.
//! - **Not further than a verified token can be.** A token verified at `now` has an `exp` at most 180 seconds ahead (60
//!   of leeway and 120 of life), so a `jti` kept past [`MAX_REPLAY_KEEP_SECS`] cannot come from one; it is refused
//!   ([`ReplayError::TooFar`]) rather than kept for ever or cut short.
//! - **A refusal changes the set in two ways only:** the housekeeping every call does first (the entries whose time has
//!   passed are removed, so [`ReplaySet::len`] can drop on a refused call), and the lengthening of a replay. No refusal
//!   adds an entry and none removes a live one.
//!
//! `jti` strings are compared to the byte and must be good ids ([`crate::JtiError`]'s rule): a control character, a
//! space or a look-alike letter outside ASCII is refused and never becomes a second spelling of another id. A clock
//! that steps back forgets nothing (an entry leaves only when `now` is past its time); one that steps far ahead
//! forgets what a step back would have kept, which is the caller's clock to keep honest.
//!
//! # What the caller does with the answer (slice 12)
//!
//! After [`crate::verify_logout_token`] has passed and [`ReplaySet::accept`] answers:
//!
//! - **`Ok(AcceptedLogout)`**: end the sessions with that session id, or when none matches (or the token has none) every
//!   session of that subject (fail closed), and answer done.
//! - **`Replayed`**: answer done and end nothing: the first delivery did it, and ending sessions is idempotent. (It never
//!   ends sessions again: that is why the next point matters.)
//! - **Ending the sessions fails after `Ok`** (a store error, a crash, a 5xx): the `jti` is already remembered, so the
//!   provider's retry would be `Replayed` and the person would stay signed in. Call [`ReplaySet::forget`] with the
//!   [`AcceptedLogout`] and answer a 5xx, so the retry is taken as a first delivery. `forget` undoes exactly that
//!   `accept`: it does nothing for a logout that was never recorded, was forgotten already, or whose entry has since gone
//!   or been made again by another `accept`.
//! - **`Full`**: the token is genuine and fresh and nothing could remember it. Refusing it would leave that person
//!   signed in, while a replay of it can only end sessions again. So **fail toward sign-out**: take the
//!   [`AcceptedLogout`] from [`Refused::into_unrecorded`], end the sessions as for `Ok`, **log the refusal** (its
//!   [`ReplayError::code`], never the token) so an operator sees the set is full, and answer done.
//! - **`Expired` or `TooFar`**: the token is already past, or is one a verified token cannot be: answer an error and end
//!   nothing.
//!
//! **One reading of the clock serves both calls.** Pass the `now` that [`crate::verify_logout_token`] was given to
//! [`ReplaySet::accept`] too: a token verified at one time and accepted at an earlier one can be further ahead than a
//! verified token may be and is refused `TooFar`, and its logout is dropped (nothing is held for a `TooFar`).
//!
//! Two limits, accepted and recorded for slice 12. On `Full` a genuine token is not remembered, so a replay of it, within
//! its 240 seconds, ends the sessions again (idempotent; it ends nothing new). And a mass logout by Gatehouse itself of
//! more than [`MAX_REPLAY_ENTRIES`] distinct sessions inside 240 seconds fills the set: the rest are taken through
//! `Full` and still end their sessions, with a refusal in the log for each.
//!
//! Neither the subject, the session id nor the `jti` is text to log or to show as it is (they pass with no character rule
//! beyond a length): they are made safe where they enter the app layer (rule U9).

use crate::claims::LEEWAY_SECS;
use crate::code::text_of_code;
use crate::jti;
use crate::logout::{LogoutToken, MAX_LOGOUT_LIFETIME_SECS};
use std::collections::BTreeMap;
use std::fmt;

/// The most `jti` values a set keeps live. A token lives at most 240 seconds in the set and the back-channel route
/// takes 60 a minute from one address (ADR-0022), so one address fills a fifth of it; the number is this crate's, not
/// the ADR's, and only goes down.
pub const MAX_REPLAY_ENTRIES: usize = 4096;
/// The longest a `jti` is kept: the leeway ahead of the clock, the life of a logout token and the leeway after it.
pub const MAX_REPLAY_KEEP_SECS: u64 = LEEWAY_SECS + MAX_LOGOUT_LIFETIME_SECS + LEEWAY_SECS;

/// The `jti` values of the logout tokens taken so far, each until its token could no longer be read.
pub struct ReplaySet {
    kept: BTreeMap<String, Entry>,
    capacity: usize,
    /// How many entries were ever made; the next entry's stamp is this plus one, so a stamp is never 0 and never twice.
    issued: u64,
}

/// A kept `jti`.
struct Entry {
    /// The second until which it is kept: `exp` plus the leeway, or the later of two when it was replayed.
    until: u64,
    /// The `accept` that made it, which [`ReplaySet::forget`] must name to undo it.
    stamp: u64,
}

impl ReplaySet {
    /// An empty set of [`MAX_REPLAY_ENTRIES`].
    pub fn new() -> Self {
        ReplaySet {
            kept: BTreeMap::new(),
            capacity: MAX_REPLAY_ENTRIES,
            issued: 0,
        }
    }

    /// An empty set of `capacity` entries, from 1 to [`MAX_REPLAY_ENTRIES`] (a set can be made smaller, never larger).
    pub fn with_capacity(capacity: usize) -> Result<Self, ReplayError> {
        if capacity == 0 || capacity > MAX_REPLAY_ENTRIES {
            return Err(ReplayError::BadCapacity);
        }
        Ok(ReplaySet {
            kept: BTreeMap::new(),
            capacity,
            issued: 0,
        })
    }

    /// How many `jti` values are kept, live or not yet removed.
    pub fn len(&self) -> usize {
        self.kept.len()
    }
    /// Whether none is kept.
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
    /// The most entries the set keeps.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Takes a logout token that passed [`crate::verify_logout_token`], at `now` (seconds since the epoch, the caller's
    /// clock): the token is consumed, its `jti` is remembered until `exp` plus the leeway, and the logout it asks for is
    /// handed back. Or says why not, in this order: the token is still readable (`exp` plus the leeway is after `now`),
    /// not further ahead than a verified token can be, then the entries whose time has passed are removed, a `jti` that is
    /// kept is a replay (and its time is made the later of the two), and a full set refuses. A refusal for a full set
    /// still holds the logout ([`Refused::into_unrecorded`]), and no other refusal does.
    pub fn accept(&mut self, token: LogoutToken, now: u64) -> Result<AcceptedLogout, Refused> {
        let (subject, sid, jti, expires_at) = token.into_parts();
        let mut logout = AcceptedLogout {
            subject,
            sid,
            jti,
            expires_at,
            stamp: 0,
        };
        match self.remember(&logout.jti, expires_at, now) {
            Ok(stamp) => {
                logout.stamp = stamp;
                Ok(logout)
            }
            Err(ReplayError::Full) => Err(Refused {
                error: ReplayError::Full,
                unrecorded: Some(logout),
            }),
            Err(error) => Err(Refused {
                error,
                unrecorded: None,
            }),
        }
    }

    /// Undoes an [`ReplaySet::accept`] whose logout could not be carried out, so the provider's retry of the same token
    /// is taken as a first delivery and not refused as a replay. Removes the entry that this `accept` made, if it is
    /// still there, and answers whether it did; touches nothing else (no housekeeping, no other entry). A logout that was
    /// never recorded (the one a full set hands back), one forgotten already, one whose entry has gone with its time, and
    /// one whose entry another `accept` has since made again, are not found and change nothing. Only for the set that
    /// made the logout.
    pub fn forget(&mut self, logout: &AcceptedLogout) -> bool {
        match self.kept.get(&logout.jti) {
            Some(entry) if logout.stamp != 0 && entry.stamp == logout.stamp => {
                self.kept.remove(&logout.jti);
                true
            }
            _ => false,
        }
    }

    /// The rules of [`ReplaySet::accept`] on a `jti` and an `exp`: the stamp of the entry it made.
    pub(crate) fn remember(
        &mut self,
        jti: &str,
        expires_at: u64,
        now: u64,
    ) -> Result<u64, ReplayError> {
        if !jti::valid(jti) {
            return Err(ReplayError::BadJti);
        }
        let until = expires_at.saturating_add(LEEWAY_SECS);
        if until <= now {
            return Err(ReplayError::Expired);
        }
        if until > now.saturating_add(MAX_REPLAY_KEEP_SECS) {
            return Err(ReplayError::TooFar);
        }
        self.kept.retain(|_, entry| entry.until > now);
        if let Some(entry) = self.kept.get_mut(jti) {
            entry.until = entry.until.max(until);
            return Err(ReplayError::Replayed);
        }
        if self.kept.len() >= self.capacity {
            return Err(ReplayError::Full);
        }
        self.issued = self.issued.saturating_add(1);
        let stamp = self.issued;
        self.kept.insert(jti.to_owned(), Entry { until, stamp });
        Ok(stamp)
    }
}

impl Default for ReplaySet {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for ReplaySet {
    /// The size and the capacity: no `jti` reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReplaySet")
            .field("len", &self.kept.len())
            .field("capacity", &self.capacity)
            .finish()
    }
}

/// A logout that the set took: the proof that its `jti` is remembered, and whose sessions it ends. Made only by
/// [`ReplaySet::accept`]. The fields are not text to log or to show as they are (rule U9).
pub struct AcceptedLogout {
    subject: Option<String>,
    sid: Option<String>,
    jti: String,
    expires_at: u64,
    /// The stamp of the entry [`ReplaySet::accept`] made for it, or 0 for a logout that nothing recorded.
    stamp: u64,
}

impl AcceptedLogout {
    /// The subject, when the token had one: a non-empty string of at most 255 bytes, with no character rule beyond.
    pub fn subject(&self) -> Option<&str> {
        self.subject.as_deref()
    }
    /// The provider's session id, when the token had one: a non-empty string of at most 255 bytes, with no character
    /// rule beyond.
    pub fn sid(&self) -> Option<&str> {
        self.sid.as_deref()
    }
    /// The `jti`: 1 to 255 bytes of visible ASCII (which holds a quote and a backslash).
    pub fn jti(&self) -> &str {
        &self.jti
    }
    /// `exp`, in seconds.
    pub fn expires_at(&self) -> u64 {
        self.expires_at
    }
}

impl fmt::Debug for AcceptedLogout {
    /// Which parts the logout has, and no value of them.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AcceptedLogout")
            .field("subject", &self.subject.is_some())
            .field("sid", &self.sid.is_some())
            .finish()
    }
}

/// Why [`ReplaySet::accept`] did not take a token.
pub struct Refused {
    error: ReplayError,
    unrecorded: Option<AcceptedLogout>,
}

impl Refused {
    /// The reason.
    pub fn error(&self) -> ReplayError {
        self.error
    }
    /// For a full set alone, the logout of a token that was genuine and fresh and that nothing could remember: ending
    /// its sessions is idempotent and refusing it would leave a person signed in, so a caller fails toward sign-out and
    /// logs the refusal. `None` for every other reason: a replay was done by its first delivery, and a token that is past
    /// or too far ahead is not one to act on.
    pub fn into_unrecorded(self) -> Option<AcceptedLogout> {
        self.unrecorded
    }
}

impl fmt::Debug for Refused {
    /// The reason, and whether a logout is held: no value of it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Refused")
            .field("error", &self.error)
            .field("unrecorded", &self.unrecorded.is_some())
            .finish()
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.error.code())
    }
}

/// Why a `jti` is not taken, or a set is not made. The words repeat nothing of the id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayError {
    /// The `jti` is not 1 to 255 bytes of visible ASCII.
    BadJti,
    /// The token's `exp` plus the leeway is not after `now`: the token cannot be read any more.
    Expired,
    /// The token's `exp` is further ahead than a verified logout token's can be.
    TooFar,
    /// The `jti` was taken before and is still kept.
    Replayed,
    /// The set is full of live entries; nothing is evicted for the new one.
    Full,
    /// A capacity of 0 or above [`MAX_REPLAY_ENTRIES`].
    BadCapacity,
}

impl ReplayError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            ReplayError::BadJti => "replay_jti_invalid",
            ReplayError::Expired => "replay_token_expired",
            ReplayError::TooFar => "replay_exp_too_far",
            ReplayError::Replayed => "replay_jti_replayed",
            ReplayError::Full => "replay_set_full",
            ReplayError::BadCapacity => "replay_capacity_invalid",
        }
    }
}

text_of_code!(ReplayError);
