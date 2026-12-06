//! Where the auth log is written (ADR-0022, "Auth log"): a seam of one method, so that a route that records an event
//! does not care whether the log is the Postgres table of slice 8 or the memory log of a server with no database.
//!
//! An event holds ids and a code. The one text of a person in it is the subject of a refused sign-in, and the log keeps
//! at most one such row for each subject for each UTC day and at most [`MAX_REFUSED_PER_DAY`] a day, so that a flood
//! of refused sign-ins cannot fill it; both stores apply the same two bounds.

use meldframe_identity::IdentityError;
use meldframe_identity_pg::{
    AuthEvent, EVENT_RETENTION_MS, EventKind, MAX_REFUSED_PER_DAY, NewEvent, PgIdentity, Recorded,
    Refused, day_of,
};
use std::sync::Mutex;

/// Something that takes the events of the auth log. Synchronous, like the identity seam: a route calls it from
/// `spawn_blocking`.
pub trait AuthLog: Send + Sync + 'static {
    /// Writes `event` at `now_ms` (see the bounds in the module documentation) and says what came of it.
    fn record(&self, event: &NewEvent, now_ms: u64) -> Result<Recorded, IdentityError>;

    /// Removes the events older than [`EVENT_RETENTION_MS`] (90 days) at `now_ms` and nothing younger; the number
    /// removed. The janitor calls it. A log that keeps nothing across a restart and has its own cap may take the
    /// default, which removes nothing.
    fn purge(&self, _now_ms: u64) -> Result<u64, IdentityError> {
        Ok(0)
    }

    /// The subjects that were refused sign-up, the latest first, at most `limit`: what the owner reads to allow one.
    /// A log that keeps no such rows takes the default, which has none.
    fn refused(&self, _limit: usize) -> Result<Vec<Refused>, IdentityError> {
        Ok(Vec::new())
    }
}

impl AuthLog for PgIdentity {
    fn record(&self, event: &NewEvent, now_ms: u64) -> Result<Recorded, IdentityError> {
        self.record_event(event, now_ms)
    }

    fn purge(&self, now_ms: u64) -> Result<u64, IdentityError> {
        self.purge_events(now_ms)
    }

    fn refused(&self, limit: usize) -> Result<Vec<Refused>, IdentityError> {
        PgIdentity::refused(self, limit)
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

    fn purge(&self, now_ms: u64) -> Result<u64, IdentityError> {
        let mut events = self.events.lock().map_err(|_| IdentityError::Unavailable)?;
        let before = events.len();
        let cut = now_ms.saturating_sub(EVENT_RETENTION_MS);
        events.retain(|e| e.at_ms >= cut);
        Ok((before - events.len()) as u64)
    }

    fn refused(&self, limit: usize) -> Result<Vec<Refused>, IdentityError> {
        let events = self.events.lock().map_err(|_| IdentityError::Unavailable)?;
        let mut latest: Vec<Refused> = Vec::new();
        for e in events.iter().filter(|e| e.kind == EventKind::SignInRefused) {
            let Some(subject) = &e.subject else { continue };
            match latest.iter_mut().find(|r| &r.subject == subject) {
                Some(seen) => seen.at_ms = seen.at_ms.max(e.at_ms),
                None => latest.push(Refused {
                    subject: subject.clone(),
                    at_ms: e.at_ms,
                }),
            }
        }
        // The same order as the table's query: latest first, then by subject.
        latest.sort_by(|a, b| {
            b.at_ms
                .cmp(&a.at_ms)
                .then_with(|| a.subject.cmp(&b.subject))
        });
        latest.truncate(limit);
        Ok(latest)
    }
}
