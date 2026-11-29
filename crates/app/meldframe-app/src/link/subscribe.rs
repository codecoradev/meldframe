//! A refused `subscribe` on the live socket (audit finding T14, issue 324): after a resync marker or a gap the app asks for
//! a subscribe on the socket it holds, and the server may refuse it. What to do about it is decided here, and the shell only
//! reports the refusal: send the subscribe again after the wait the server named (half a second to a second when it named none), at most
//! `MAX_SUBSCRIBE_RETRIES` times, then give the connection up (a wait the server names is cut at `MAX_RETRY_AFTER_MS`, so
//! a server cannot park the stream with a huge one; the wait is never shorter than the server named and is spread over up to a quarter
//! more, `retry_wait`); a `bad_request` means the subscribe came before the marker,
//! which is on its way, so wait for it; any other refusal will not get better by waiting. Time arrives as a number.

use super::jitter;

/// Most times a refused `subscribe` is sent again before the connection counts as lost.
pub const MAX_SUBSCRIBE_RETRIES: u32 = 3;
/// The top of the wait before sending a refused `subscribe` again when the server named no time (the wait is in
/// `[RETRY_FALLBACK_MS / 2, RETRY_FALLBACK_MS]`, see `retry_wait`).
pub const RETRY_FALLBACK_MS: u64 = 1_000;
/// The longest wait before a refused `subscribe` is sent again, whatever the server names: a hostile or faulty server must not
/// be able to park the stream for hours (the reader of the frame takes a wait up to 2^53 - 1 ms). The one rule that differs
/// from the TypeScript on purpose: its `setTimeout` overflowed above 2^31 - 1 ms and fired at once.
pub const MAX_RETRY_AFTER_MS: u64 = 30_000;
/// The longest a refused `subscribe` waits in all, the wait the server named (cut at `MAX_RETRY_AFTER_MS`) and the extra of
/// the jitter together.
pub const MAX_SUBSCRIBE_WAIT_MS: u64 = 60_000;

/// How long to wait before a refused `subscribe` is sent again, retry number `attempt`. A wait the server named is the
/// least the app waits (it is the server's instruction): up to a quarter of it is added, from `seed` (`jitter::seed`) and the
/// number of the retry, so that clients refused together do not come back together. With none named the fixed second becomes
/// a wait in `[RETRY_FALLBACK_MS / 2, RETRY_FALLBACK_MS]`. The same inputs give the same wait; no wait passes
/// `MAX_SUBSCRIBE_WAIT_MS`.
pub fn retry_wait(retry_after_ms: Option<u64>, seed: u64, attempt: u32) -> u64 {
    let wait = match retry_after_ms {
        Some(named) => {
            let named = named.min(MAX_RETRY_AFTER_MS);
            named + jitter::spread(seed, attempt, named / 4)
        }
        None => RETRY_FALLBACK_MS / 2 + jitter::spread(seed, attempt, RETRY_FALLBACK_MS / 2),
    };
    wait.min(MAX_SUBSCRIBE_WAIT_MS)
}

/// What to do with a refused `subscribe`.
#[derive(Debug, PartialEq, Eq)]
pub enum SubscribeRefusal {
    /// Send it again after `after_ms` (this is retry number `attempt`, from 1).
    Retry { attempt: u32, after_ms: u64 },
    /// Do nothing: the marker it waits for is on its way.
    Wait,
    /// Give the connection up: it goes offline and reconnects from the last confirmed number.
    Lost,
}

/// The retries of a refused `subscribe` that are under way: how many were made, from which number the subscribe asks,
/// and when the next one is due.
#[derive(Debug, Default)]
pub struct Resubscribe {
    tries: u32,
    after_seq: u64,
    due: Option<u64>,
}

impl Resubscribe {
    /// A subscribe that is not a retry goes out from `after_seq`: the count starts again and a retry that waited is cancelled.
    pub fn start(&mut self, after_seq: u64) {
        *self = Resubscribe {
            tries: 0,
            after_seq,
            due: None,
        };
    }

    /// Forget it all: the connection is new, or gone.
    pub fn clear(&mut self) {
        *self = Resubscribe::default();
    }

    /// The server refused the subscribe with `code` (`None`: none, or one that cannot be read) and asked for a wait of
    /// `retry_after_ms`, at `now_ms`; `seed` spreads the wait (`retry_wait`). A refusal while a retry waits answers a subscribe that is already being replaced:
    /// it is nothing.
    pub fn on_refused(
        &mut self,
        code: Option<&str>,
        retry_after_ms: Option<u64>,
        now_ms: u64,
        seed: u64,
    ) -> SubscribeRefusal {
        if self.due.is_some() {
            return SubscribeRefusal::Wait;
        }
        match code {
            Some("rate_limited" | "unavailable") if self.tries >= MAX_SUBSCRIBE_RETRIES => {
                SubscribeRefusal::Lost
            }
            Some("rate_limited" | "unavailable") => {
                self.tries += 1;
                let after_ms = retry_wait(retry_after_ms, seed, self.tries);
                self.due = Some(now_ms.saturating_add(after_ms));
                SubscribeRefusal::Retry {
                    attempt: self.tries,
                    after_ms,
                }
            }
            Some("bad_request") => SubscribeRefusal::Wait,
            _ => SubscribeRefusal::Lost,
        }
    }

    /// The number a retry that is due asks from, once; `None` while nothing is due.
    pub fn take_due(&mut self, now_ms: u64) -> Option<u64> {
        if self.due.is_some_and(|at| at <= now_ms) {
            self.due = None;
            return Some(self.after_seq);
        }
        None
    }
}
