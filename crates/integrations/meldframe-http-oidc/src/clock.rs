//! The wall clock of the client: whole seconds since the epoch, behind a trait so that a test moves it.
//!
//! The cache ages of the discovery document and the key set, and the time every token is judged at, come from here and
//! from nowhere else (ADR-0022, Keys, clock, replay: "the wall clock the server already has, injected as a trait so
//! tests move it"). The timeouts of the network are not on this clock: they are the runtime's, in real time.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch. The server hands over its own `now()`; a test hands over one it can move.
pub trait Clock: Send + Sync + fmt::Debug {
    fn now(&self) -> u64;
}

/// The system's wall clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
}
