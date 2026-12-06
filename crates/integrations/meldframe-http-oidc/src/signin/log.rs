//! Where the auth log is written (ADR-0022, "Auth log"): a seam of one method, so that a route that records an event
//! does not care whether the log is the Postgres table of slice 8 or the memory log of a server with no database.
//!
//! An event holds ids and a code. The one text of a person in it is the subject of a refused sign-in, and the log keeps
//! at most one such row for each subject for each UTC day and at most [`MAX_REFUSED_PER_DAY`] a day, so that a flood
//! of refused sign-ins cannot fill it; both stores apply the same two bounds.

use meldframe_identity::IdentityError;
use meldframe_identity_pg::{
    AuthEvent, EventKind, MAX_REFUSED_PER_DAY, NewEvent, PgIdentity, Recorded, day_of,
};
use std::sync::Mutex;

/// Something that takes the events of the auth log. Synchronous, like the identity seam: a route calls it from
/// `spawn_blocking`.
pub trait AuthLog: Send + Sync + 'static {
    /// Writes `event` at `now_ms` (see the bounds in the module documentation) and says what came of it.
    fn record(&self, event: &NewEvent, now_ms: u64) -> Result<Recorded, IdentityError>;
}

impl AuthLog for PgIdentity {
    fn record(&self, event: &NewEvent, now_ms: u64) -> Result<Recorded, IdentityError> {
        self.record_event(event, now_ms)
    }
}

/// The most events the memory log holds; the oldest goes first. A memory log is for a server that keeps nothing across
/// a restart, so a cap is all the retention it needs.
pub const MEMORY_LOG_CAP: usize = 10_000;

/// The auth log in memory, with the two bounds of the table on refused sign-ins.
#[derive(Debug, Default)]
pub struct MemoryLog {
    events: Mutex<Vec<AuthEvent>>,
}

impl MemoryLog {
    /// An empty log.
    pub fn new() -> Self {
        Self::default()
    }

    /// The events written so far, oldest first.
    pub fn events(&self) -> Vec<AuthEvent> {
        self.events
            .lock()
            .map(|e| e.clone())
            .unwrap_or_else(|p| p.into_inner().clone())
    }
}

impl AuthLog for MemoryLog {
    fn record(&self, event: &NewEvent, now_ms: u64) -> Result<Recorded, IdentityError> {
        let mut events = self.events.lock().map_err(|_| IdentityError::Unavailable)?;
        if event.kind() == EventKind::SignInRefused {
            let day = day_of(now_ms);
            let today =
                |e: &&AuthEvent| e.kind == EventKind::SignInRefused && day_of(e.at_ms) == day;
            if events
                .iter()
                .filter(today)
                .any(|e| e.subject.as_deref() == event.subject())
            {
                return Ok(Recorded::AlreadyToday);
            }
            if events.iter().filter(today).count() >= MAX_REFUSED_PER_DAY {
                return Ok(Recorded::DayFull);
            }
        }
        if events.len() >= MEMORY_LOG_CAP {
            events.remove(0);
        }
        events.push(AuthEvent {
            kind: event.kind(),
            person: event.person().cloned(),
            workspace: event.workspace().cloned(),
            grant: event.grant().cloned(),
            code: event.code().to_owned(),
            subject: event.subject().map(str::to_owned),
            at_ms: now_ms,
        });
        Ok(Recorded::Written)
    }
}
