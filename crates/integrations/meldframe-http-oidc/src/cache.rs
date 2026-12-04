//! The cache of a document the provider serves (the discovery document, the key set) and the rules of its refresh
//! (ADR-0022, Agent tokens: "fresh 1 hour, served stale up to 24 hours when Gatehouse cannot be reached, one refetch per
//! minute at most for an unknown `kid`").
//!
//! One value is held, with the second it was fetched. A request asks for a value that is [`satisfied`](Cache::get) (a
//! key set that holds the `kid` of its token, say), and the rules are:
//!
//! - held, younger than an hour and satisfied: used, no call;
//! - held, and either an hour old or not satisfied: fetched again, unless an attempt was made less than a minute ago;
//! - that fetch failed, or was not allowed: the held value is served when it is satisfied and under 24 hours old (a
//!   stale value is served, and so is a fresh one that already has the answer), else the refusal is
//!   `Unavailable`; a key set that does not hold the `kid` of a token is `Unavailable` too, because a rotation that
//!   landed inside the minute looks the same and must not discard a good credential (the ADR accepts that the client
//!   retries);
//! - nothing held: fetched, and after a failed attempt tried again after 5 seconds, not a minute (a server that starts
//!   before the provider does must not wait a minute for its first sign-in);
//! - a fetch that succeeded is the answer for everyone who was waiting for it, satisfied or not: a `kid` that is not in
//!   the key set that was just fetched is not a key, and the callers who asked before it finished are told that;
//! - a fetch is single flight: callers that arrive while one runs wait for it (whatever their own state would say, and
//!   so a cold start's burst is not told "come back"), so a burst of tokens costs one request. A caller that waited
//!   for a fetch that failed is told what the rules say for an attempt that was just made: the held value when it
//!   may be served, else `Unavailable`.
//!
//! A clock that steps is read with the distance between two times, not their order, so a step backwards ages a value
//! as a step forwards does, and cannot keep one fresh for hours.

use crate::clock::Clock;
use crate::error::{Cause, OidcError};
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::Mutex as AsyncMutex;

/// How long a value is fresh: one hour.
pub const FRESH_SECS: u64 = 3600;
/// How long a stale value may still be served when the provider cannot be reached: 24 hours.
pub const STALE_SECS: u64 = 24 * 3600;
/// The least time between two attempts to fetch while a value is held: one minute.
pub const REFETCH_SECS: u64 = 60;
/// The least time between two attempts while nothing is held: 5 seconds.
pub const FIRST_RETRY_SECS: u64 = 5;

struct Held<T> {
    value: Arc<T>,
    fetched_at: u64,
}

struct State<T> {
    held: Option<Held<T>>,
    last_attempt: Option<u64>,
    /// Counts the fetches that succeeded, so a waiter knows that one finished after it arrived.
    generation: u64,
}

pub(crate) struct Cache<T> {
    state: Mutex<State<T>>,
    flight: AsyncMutex<()>,
}

enum Decision<T> {
    Use(Arc<T>),
    Fetch,
    Refuse,
}

impl<T> Cache<T> {
    pub(crate) fn new() -> Cache<T> {
        Cache {
            state: Mutex::new(State {
                held: None,
                last_attempt: None,
                generation: 0,
            }),
            flight: AsyncMutex::new(()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The value, fetched with `fetch` when the rules say so. `satisfied` says whether a held value has the answer.
    pub(crate) async fn get<S, F, Fut>(
        &self,
        clock: &dyn Clock,
        satisfied: S,
        fetch: F,
    ) -> Result<Arc<T>, OidcError>
    where
        S: Fn(&T) -> bool,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, OidcError>>,
    {
        let arrived = {
            let st = self.lock();
            match decide(&st, clock.now(), &satisfied) {
                Decision::Use(value) => return Ok(value),
                // A fetch that is running now is the answer for this call too, whatever the last attempt's time says.
                Decision::Refuse if self.flight.try_lock().is_err() => st.generation,
                Decision::Refuse => return Err(OidcError::Unavailable(Cause::Backoff)),
                Decision::Fetch => st.generation,
            }
        };
        let _flight = self.flight.lock().await;
        let started = clock.now();
        {
            let mut st = self.lock();
            if st.generation != arrived
                && let Some(held) = &st.held
            {
                // A fetch finished while this call waited for its turn: its answer is the answer.
                return Ok(held.value.clone());
            }
            match decide(&st, started, &satisfied) {
                Decision::Use(value) => return Ok(value),
                Decision::Refuse => return Err(OidcError::Unavailable(Cause::Backoff)),
                Decision::Fetch => st.last_attempt = Some(started),
            }
        }
        let fetched = fetch().await;
        let finished = clock.now();
        let mut st = self.lock();
        match fetched {
            Ok(value) => {
                let value = Arc::new(value);
                st.held = Some(Held {
                    value: value.clone(),
                    fetched_at: finished,
                });
                st.generation += 1;
                Ok(value)
            }
            Err(error) => match &st.held {
                Some(held)
                    if age(held.fetched_at, finished) < STALE_SECS && satisfied(&held.value) =>
                {
                    Ok(held.value.clone())
                }
                _ => Err(error),
            },
        }
    }
}

/// The distance between two times, in either order.
fn age(then: u64, now: u64) -> u64 {
    now.abs_diff(then)
}

fn allowed(last: Option<u64>, now: u64, least: u64) -> bool {
    last.is_none_or(|last| age(last, now) >= least)
}

fn decide<T>(st: &State<T>, now: u64, satisfied: &impl Fn(&T) -> bool) -> Decision<T> {
    let Some(held) = &st.held else {
        return if allowed(st.last_attempt, now, FIRST_RETRY_SECS) {
            Decision::Fetch
        } else {
            Decision::Refuse
        };
    };
    let age = age(held.fetched_at, now);
    let has_answer = satisfied(&held.value);
    if age < FRESH_SECS && has_answer {
        return Decision::Use(held.value.clone());
    }
    if allowed(st.last_attempt, now, REFETCH_SECS) {
        return Decision::Fetch;
    }
    // An attempt was made less than a minute ago. A value that has the answer and is not too old is served (stale, or
    // fresh and asked again); one that does not is no answer, and the caller is told to come back.
    if has_answer && age < STALE_SECS {
        Decision::Use(held.value.clone())
    } else {
        Decision::Refuse
    }
}
