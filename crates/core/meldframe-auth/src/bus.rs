//! The revocation bus: how a session that ended reaches the sockets that were opened by it (ADR-0022, slice 3b).
//!
//! It is not a channel: a shared epoch and a bounded window of the sessions revoked most recently. A socket reads the
//! epoch on its own tick (one atomic load), and only when it moved asks [`RevocationBus::since`] whether its session
//! is among those revoked since it looked. The window holds [`RevocationBus::WINDOW`] names, so a socket that looked
//! long ago, or a burst of revocations, can find that it cannot tell: the answer is then [`Revoked::Unknown`], never
//! a guess, and the socket asks the authority ([`crate::Authenticator::is_current`]). The bus is a hint that makes
//! the common case fast; no rule depends on a message having arrived.

use crate::SessionRef;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// What the bus can say of one session since an epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revoked {
    /// The session was revoked after that epoch.
    Yes,
    /// Nothing was revoked after that epoch but other sessions, and the window still covers all of them.
    No,
    /// The window no longer covers every revocation since that epoch: ask the authority.
    Unknown,
}

/// The bus. One is shared by an authenticator (which publishes) and the sockets of its server (which read).
#[derive(Debug, Default)]
pub struct RevocationBus {
    epoch: AtomicU64,
    recent: Mutex<VecDeque<(u64, SessionRef)>>,
}

impl RevocationBus {
    /// How many revocations the bus remembers.
    pub const WINDOW: usize = 1024;

    pub fn new() -> Self {
        Self::default()
    }

    fn window(&self) -> MutexGuard<'_, VecDeque<(u64, SessionRef)>> {
        // A panic while the window was held leaves a list that is still a list of revocations.
        self.recent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The number of revocations published so far: it moves when, and only when, one is published.
    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    /// Announce that `session` ended: the epoch moves and the name enters the window.
    pub fn publish(&self, session: SessionRef) {
        let mut recent = self.window();
        let epoch = self.epoch.load(Ordering::Relaxed) + 1;
        recent.push_back((epoch, session));
        while recent.len() > Self::WINDOW {
            recent.pop_front();
        }
        // After the name is in the window, so a reader that sees the new epoch finds the name.
        self.epoch.store(epoch, Ordering::Release);
    }

    /// Whether `session` was revoked after the epoch `seen`.
    pub fn since(&self, seen: u64, session: &SessionRef) -> Revoked {
        let recent = self.window();
        if recent.iter().any(|(e, s)| *e > seen && s == session) {
            return Revoked::Yes;
        }
        let now = self.epoch.load(Ordering::Acquire);
        // The window is the last epochs without a gap, so it covers `seen` when its oldest entry follows it.
        match recent.front() {
            _ if now <= seen => Revoked::No,
            Some((oldest, _)) if *oldest <= seen.saturating_add(1) => Revoked::No,
            _ => Revoked::Unknown,
        }
    }
}
