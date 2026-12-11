//! The timing of the live connection: what the app remembers beyond the public state (failed attempts, when the shell
//! last heard from the server, since when the connection is live, whether a subscribe for a gap is out) and the
//! backoff (plain and jittered), and the retries of a subscribe the server refused (`crate::link::subscribe`). Time arrives as a number (`now_ms`, the
//! shell's clock); nothing here reads a clock.

use super::jitter;
use super::subscribe::{Resubscribe, SubscribeRefusal};

/// A live connection that has been silent this long is dropped. The server sends a heartbeat when it has
/// said nothing for 15 seconds, so three are missed by then.
pub const SILENT_MS: u64 = 45_000;
/// A first connection or a reconnect attempt that has not reached `Connected` after this long has failed.
pub const ATTEMPT_MS: u64 = 10_000;
/// A connection that stayed live this long is stable: the backoff starts again from the first step.
pub const STABLE_MS: u64 = 10_000;
/// Resync markers the app answers with a subscribe, one after the other with no op applied between them, before it counts
/// the connection as lost and backs off: a server that answers every subscribe with a marker cannot keep the app subscribing
/// at once for ever.
pub const MAX_MARKERS: u32 = 4;
const BACKOFF_FIRST_MS: u64 = 1_000;
const BACKOFF_MAX_MS: u64 = 30_000;

/// What the app remembers about the connection beyond the public state.
#[derive(Debug, Default)]
pub struct Link {
    /// Failed attempts since the connection was last stable.
    failures: u32,
    /// When the shell last heard from the server, or started the attempt that is under way.
    heard_ms: u64,
    /// The latest instant any action brought (an attempt, a frame, a tick): the seed of the jitter of the next wait.
    seen_ms: u64,
    /// When the connection became live, until it drops.
    live_since: Option<u64>,
    /// A subscribe for a gap is out; no second one until a frame is applied or the connection is new.
    resub: bool,
    /// The retries of that subscribe, when the server refuses it.
    retry: Resubscribe,
    /// The number the latest subscribe asked from (`Effect::Subscribe`).
    asked: Option<u64>,
    /// Markers answered with a subscribe since an op was applied or an attempt began.
    markers: u32,
}

/// How long to wait before attempt number `step + 1` when no jitter is applied: 1 s, doubling, up to 30 s. This is the
/// top of the window of `jittered_backoff`.
pub fn backoff(step: u32) -> u64 {
    let doubled = BACKOFF_FIRST_MS.saturating_mul(1u64 << step.saturating_sub(1).min(20));
    doubled.min(BACKOFF_MAX_MS)
}

/// `backoff(step)` with "equal jitter": half of it, plus a part of the other half chosen by `seed` (`jitter::seed`) and the
/// step. The wait is always in `[backoff / 2, backoff]`, so it never passes the 30 s cap, the first one is at least
/// 500 ms, and the window of each step starts where the one before it ended (until the cap). A server that restarts is
/// then not met by every client at the same instants: with the same inputs the answer is the same, so the app stays a
/// pure function of its actions.
pub fn jittered_backoff(step: u32, seed: u64) -> u64 {
    let base = backoff(step);
    let half = base / 2;
    half + jitter::spread(seed, step, base - half)
}

impl Link {
    /// An attempt starts (the first one, or a reconnect).
    pub fn attempt(&mut self, now_ms: u64) {
        self.heard_ms = now_ms;
        self.seen(now_ms);
        self.resub = false;
        self.markers = 0;
        self.retry.clear();
    }

    /// The transport is subscribed.
    pub fn live(&mut self, now_ms: u64) {
        self.heard_ms = now_ms;
        self.seen(now_ms);
        self.live_since = Some(now_ms);
        self.resub = false;
        self.retry.clear();
    }

    /// The connection dropped or an attempt failed: how long to wait before the next one, from `jittered_backoff` with
    /// a seed of the `actor` and the latest instant the app saw (`jitter`).
    pub fn failed(&mut self, actor: &str) -> u64 {
        self.failures = self.failures.saturating_add(1);
        self.live_since = None;
        self.retry.clear();
        jittered_backoff(self.failures, jitter::seed(actor, self.seen_ms))
    }

    /// An action brought the instant `now_ms`; a clock that goes back is not followed.
    pub fn seen(&mut self, now_ms: u64) {
        self.seen_ms = self.seen_ms.max(now_ms);
    }

    /// The file was loaded again: the connection is no longer live.
    pub fn reloaded(&mut self) {
        self.live_since = None;
        self.retry.clear();
    }

    /// Failed attempts since the connection was last stable.
    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// How long the shell has heard nothing.
    pub fn silent_for(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.heard_ms)
    }

    /// Something arrived while live.
    pub fn heard(&mut self, now_ms: u64) {
        self.heard_ms = now_ms;
        self.seen(now_ms);
        self.stable(now_ms);
    }

    /// A connection that stayed live long enough starts the backoff again.
    pub fn stable(&mut self, now_ms: u64) {
        if self
            .live_since
            .is_some_and(|since| now_ms.saturating_sub(since) >= STABLE_MS)
        {
            self.failures = 0;
        }
    }

    /// A subscribe for a gap or a marker goes out, asking from `after_seq`: it is not a retry, so the count starts again.
    pub fn resubscribing(&mut self, after_seq: u64) {
        self.resub = true;
        self.retry.start(after_seq);
    }

    /// The server refused the subscribe that is out, with `code` and a wait of `retry_after_ms`: what to do (the wait is
    /// jittered from the `actor` and the latest instant, `subscribe::retry_wait`). `None` when no
    /// subscribe is out (it was answered, a frame was applied, or the connection is new): such a refusal is stale.
    pub fn subscribe_refused(
        &mut self,
        code: Option<&str>,
        retry_after_ms: Option<u64>,
        now_ms: u64,
        actor: &str,
    ) -> Option<SubscribeRefusal> {
        self.seen(now_ms);
        let seed = jitter::seed(actor, self.seen_ms);
        self.resub
            .then(|| self.retry.on_refused(code, retry_after_ms, now_ms, seed))
    }

    /// The number a refused subscribe asks from again, once its wait is over; the retry is the same subscribe, so the
    /// count goes on.
    pub fn take_due_subscribe(&mut self, now_ms: u64) -> Option<u64> {
        if self.resub {
            self.retry.take_due(now_ms)
        } else {
            None
        }
    }

    /// Whether a subscribe for a gap is out.
    pub fn is_resubscribing(&self) -> bool {
        self.resub
    }

    /// A frame was applied: the subscribe for a gap did its work.
    pub fn gap_closed(&mut self) {
        self.resub = false;
        self.markers = 0;
        self.retry.clear();
    }

    /// A subscribe goes out asking from `after_seq`.
    pub fn asked(&mut self, after_seq: u64) {
        self.asked = Some(after_seq);
    }

    /// The number the latest subscribe asked from, if one went out.
    pub fn asked_from(&self) -> Option<u64> {
        self.asked
    }

    /// A marker arrived and the app means to subscribe again: false when that has happened [`MAX_MARKERS`] times with no
    /// op applied between, so the caller treats the connection as lost.
    pub fn marker_run(&mut self) -> bool {
        self.markers = self.markers.saturating_add(1);
        self.markers <= MAX_MARKERS
    }
}
