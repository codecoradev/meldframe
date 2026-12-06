//! The janitor (ADR-0022, "Storage"): the periodic clean-up of what sign-in leaves behind.
//!
//! One pass removes the sessions that ended or ran out of time, the login attempts that are no longer live (both through
//! the seam's `purge`) and the auth events older than their retention, 90 days (through [`crate::AuthLog::purge`]).
//! Grants are never removed. The server has no job runner, so [`Janitor::run`] is a future that the host spawns beside
//! the live timer: it makes a pass at once (a server that restarts more often than the cadence would otherwise never
//! clean) and then one for each [`JANITOR_EVERY`] of the runtime's clock, an hour by default. Which instant a pass
//! judges by is the wall clock of the sign-in routes, so a test moves both the cadence (tokio's paused time) and the
//! clock of the pass.
//!
//! A pass that fails (the store or the log cannot answer) writes one line on the standard error, with no text of the
//! error beyond its code, and the next one runs on time. Nothing here ends a session that is live: the rule of what
//! the purge removes is the negation of the rule that finds a session, tested at the store.

use crate::AuthLog;
use crate::signin::{Service, SignInRoutes};
use meldframe_auth::{SessionLimits, WallClock};
use meldframe_identity::{IdentityError, IdentityStore};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::MissedTickBehavior;

/// How often the janitor passes: an hour.
pub const JANITOR_EVERY: Duration = Duration::from_secs(3600);

/// What one pass removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Swept {
    /// Sessions that had ended or had run out of time.
    pub sessions: usize,
    /// Login attempts that were no longer live.
    pub attempts: usize,
    /// Auth events past their retention.
    pub events: u64,
}

/// The periodic clean-up. Clone it to keep a copy; the clones share the store and the log.
pub struct Janitor<S> {
    store: Arc<Mutex<S>>,
    log: Arc<dyn AuthLog>,
    clock: WallClock,
    limits: SessionLimits,
    every: Duration,
}

impl<S> Clone for Janitor<S> {
    fn clone(&self) -> Self {
        Janitor {
            store: self.store.clone(),
            log: self.log.clone(),
            clock: self.clock.clone(),
            limits: self.limits,
            every: self.every,
        }
    }
}

impl<S> std::fmt::Debug for Janitor<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Janitor")
            .field("every", &self.every)
            .finish_non_exhaustive()
    }
}

impl<S: IdentityStore + Send + 'static> Janitor<S> {
    /// A janitor over `store` and `log` that judges by `clock` and `limits`, passing every [`JANITOR_EVERY`].
    pub fn new(
        store: Arc<Mutex<S>>,
        log: Arc<dyn AuthLog>,
        clock: WallClock,
        limits: SessionLimits,
    ) -> Self {
        Janitor {
            store,
            log,
            clock,
            limits,
            every: JANITOR_EVERY,
        }
    }

    /// The same janitor passing every `every`; a zero time is refused (a loop with no wait would not let anything else
    /// run).
    pub fn every(mut self, every: Duration) -> Option<Self> {
        if every.is_zero() {
            return None;
        }
        self.every = every;
        Some(self)
    }

    /// One pass at the wall clock's time, on the calling thread (the store is synchronous and, for Postgres, blocks on
    /// its own runtime: call it from a plain thread or `spawn_blocking`). The log is purged even when the store
    /// could not be, and the first failure is the answer.
    pub fn pass(&self) -> Result<Swept, IdentityError> {
        let now = (self.clock)();
        let purged = match self.store.lock() {
            Ok(mut store) => store.purge(now, &self.limits),
            Err(_) => Err(IdentityError::Unavailable),
        };
        let events = self.log.purge(now);
        let purged = purged?;
        Ok(Swept {
            sessions: purged.sessions,
            attempts: purged.attempts,
            events: events?,
        })
    }

    /// Passes now and then every `every` until the future is dropped. The host spawns it.
    pub async fn run(self) {
        let mut tick = tokio::time::interval(self.every);
        // A pass that took longer than the cadence is not made up for by a burst: the next one starts a cadence later.
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let pass = self.clone();
            let done = tokio::task::spawn_blocking(move || pass.pass()).await;
            if !matches!(done, Ok(Ok(_))) {
                eprintln!("meldframe-http-oidc: a janitor pass did not finish");
            }
        }
    }
}

impl<S: IdentityStore + Send + 'static> SignInRoutes<S> {
    /// The janitor of these routes' store and log, on their clock and with their session limits: the host spawns
    /// [`Janitor::run`] beside the other timers of the server.
    pub fn janitor(&self) -> Janitor<S> {
        let svc: Arc<Service<S>> = self.service();
        Janitor::new(
            svc.store.clone(),
            svc.log.clone(),
            svc.config.wall_clock.clone(),
            svc.config.limits,
        )
    }
}
