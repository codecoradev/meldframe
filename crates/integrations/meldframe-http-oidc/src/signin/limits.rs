//! The rate limits of the sign-in routes: at most `max` calls in any `span` for each client address, counted in memory
//! so that no address is stored (ADR-0022, "Keys, clock, replay, rate limits").
//!
//! The limiter of the rest of the server is a token bucket whose refill is a whole number a second, which cannot say
//! "10 a minute". This is a sliding window on the wall clock that the routes already hold. A call that is refused is
//! not counted, so a client that keeps trying does not keep itself out. The table is capped: at its cap the key that was
//! used longest ago is forgotten, never the whole table.

use meldframe_auth::WallClock;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

/// Most client keys one window keeps.
const MAX_KEYS: usize = 10_000;

/// See the module documentation.
pub(crate) struct Window {
    max: usize,
    span_ms: u64,
    clock: WallClock,
    keys: usize,
    table: Mutex<HashMap<String, VecDeque<u64>>>,
}

impl Window {
    pub(crate) fn new(max: u32, span_ms: u64, clock: WallClock) -> Self {
        Window::with_keys(max, span_ms, clock, MAX_KEYS)
    }

    pub(crate) fn with_keys(max: u32, span_ms: u64, clock: WallClock, keys: usize) -> Self {
        Window {
            max: usize::try_from(max).unwrap_or(usize::MAX).max(1),
            span_ms: span_ms.max(1),
            clock,
            keys: keys.max(1),
            table: Mutex::default(),
        }
    }

    /// Counts a call of `key` now, or says how long until one more is allowed.
    pub(crate) fn check(&self, key: &str) -> Result<(), Duration> {
        let now = (self.clock)();
        let mut table = self.table.lock().unwrap_or_else(|p| p.into_inner());
        if !table.contains_key(key) && table.len() >= self.keys {
            Self::make_room(&mut table, now, self.span_ms, self.keys);
        }
        let calls = table.entry(key.to_owned()).or_default();
        // A time ahead of the clock is from a clock that stepped back: it counts for nothing.
        calls.retain(|at| *at <= now && now - *at < self.span_ms);
        if calls.len() >= self.max {
            let wait = self.span_ms - (now - calls[0]);
            return Err(Duration::from_millis(wait.max(1)));
        }
        calls.push_back(now);
        Ok(())
    }

    /// Forgets the keys with nothing left in the window, and, when that is not enough, the key used longest ago.
    fn make_room(table: &mut HashMap<String, VecDeque<u64>>, now: u64, span_ms: u64, keys: usize) {
        table.retain(|_, calls| {
            calls
                .back()
                .is_some_and(|at| now.saturating_sub(*at) < span_ms)
        });
        if table.len() < keys {
            return;
        }
        let oldest = table
            .iter()
            .min_by_key(|(_, calls)| calls.back().copied().unwrap_or(0))
            .map(|(key, _)| key.clone());
        if let Some(key) = oldest {
            table.remove(&key);
        }
    }

    /// How many keys are kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.table.lock().unwrap_or_else(|p| p.into_inner()).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn clock() -> (Arc<AtomicU64>, WallClock) {
        let now = Arc::new(AtomicU64::new(10_000_000));
        let seen = now.clone();
        (now, Arc::new(move || seen.load(Ordering::SeqCst)))
    }

    #[test]
    fn the_eleventh_call_in_a_minute_waits_for_the_first_to_leave_the_window() {
        let (now, wall) = clock();
        let window = Window::new(10, 60_000, wall);
        for _ in 0..10 {
            assert!(window.check("a").is_ok());
            now.fetch_add(1_000, Ordering::SeqCst);
        }
        // Ten calls in the last ten seconds: the first was 10 s ago, so 50 s until it leaves.
        assert_eq!(window.check("a"), Err(Duration::from_millis(50_000)));
        assert!(window.check("b").is_ok(), "another address has its own");
        now.fetch_add(50_000, Ordering::SeqCst);
        assert!(window.check("a").is_ok());
    }

    #[test]
    fn a_refused_call_does_not_extend_the_window() {
        let (now, wall) = clock();
        let window = Window::new(1, 10_000, wall);
        assert!(window.check("a").is_ok());
        for _ in 0..50 {
            now.fetch_add(100, Ordering::SeqCst);
            assert!(window.check("a").is_err());
        }
        now.fetch_add(10_000, Ordering::SeqCst);
        assert!(window.check("a").is_ok());
    }

    #[test]
    fn a_clock_that_steps_back_does_not_lock_a_key_for_the_length_of_the_step() {
        let (now, wall) = clock();
        let window = Window::new(1, 60_000, wall);
        assert!(window.check("a").is_ok());
        now.store(10_000_000 - 3_600_000, Ordering::SeqCst);
        assert!(window.check("a").is_ok());
    }

    #[test]
    fn the_table_is_capped_and_forgets_the_key_used_longest_ago() {
        let (now, wall) = clock();
        let window = Window::with_keys(1, 600_000, wall, 3);
        for key in ["a", "b", "c"] {
            assert!(window.check(key).is_ok());
            now.fetch_add(1, Ordering::SeqCst);
        }
        assert!(window.check("d").is_ok());
        assert_eq!(window.len(), 3);
        assert!(window.check("a").is_ok(), "the oldest key was forgotten");
        assert!(window.check("c").is_err(), "a newer key is still counted");
    }
}
