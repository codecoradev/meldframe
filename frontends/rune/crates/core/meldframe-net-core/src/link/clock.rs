//! The two clocks the link reads, behind one trait so a native test moves time by hand: the monotonic one the link's own timers run
//! on (a tick, a ping, a backoff, a poll), and the wall clock the app layer's stamps are written with.

use std::cell::Cell;
use std::rc::Rc;

/// The clocks of a driver. The browser's reads `performance.now()` and `Date.now()`.
pub trait Clock {
    /// Milliseconds on a clock that never goes back, counted from any start: only moments of this clock are compared with each
    /// other, so it is not a time to show or to send.
    fn mono_ms(&self) -> u64;
    /// The wall clock in milliseconds (the shell's time, which an action carries as `now_ms`).
    fn wall_ms(&self) -> u64;
}

/// A clock a test moves: both readings are one number, advanced by hand (or set apart with `set_wall`).
#[derive(Debug, Default, Clone)]
pub struct ManualClock {
    mono: Rc<Cell<u64>>,
    wall: Rc<Cell<u64>>,
}

impl ManualClock {
    pub fn new() -> ManualClock {
        ManualClock::default()
    }

    /// Both clocks forward by `ms`.
    pub fn advance(&self, ms: u64) {
        self.mono.set(self.mono.get().saturating_add(ms));
        self.wall.set(self.wall.get().saturating_add(ms));
    }

    /// The wall clock alone to `ms`, as a person or an NTP step would move it.
    pub fn set_wall(&self, ms: u64) {
        self.wall.set(ms);
    }
}

impl Clock for ManualClock {
    fn mono_ms(&self) -> u64 {
        self.mono.get()
    }

    fn wall_ms(&self) -> u64 {
        self.wall.get()
    }
}

/// A point of the monotonic clock, in milliseconds. A method that takes `now` and a moment that is `self` cannot be given the
/// wrong way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(u64);

impl Moment {
    /// The moment `now` is.
    pub fn at(now: u64) -> Moment {
        Moment(now)
    }

    /// `now + ms` (it does not wrap).
    pub fn after(now: u64, ms: u64) -> Moment {
        Moment(now.saturating_add(ms))
    }

    /// How far this moment is from `now` (`0` when it is due or past).
    pub fn until(self, now: u64) -> u64 {
        self.0.saturating_sub(now)
    }

    /// Whether this moment is due at `now` (now or past).
    pub fn due_at(self, now: u64) -> bool {
        now >= self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_in_the_future_is_that_far_away() {
        assert_eq!(Moment::after(400, 600).until(400), 600);
        assert_eq!(Moment::at(1_000).until(400), 600);
    }

    #[test]
    fn a_moment_that_is_due_or_past_is_zero_away_and_due() {
        assert_eq!(Moment::at(400).until(400), 0);
        assert_eq!(Moment::at(400).until(1_000), 0);
        assert!(Moment::at(400).due_at(400));
        assert!(Moment::at(400).due_at(1_000));
        assert!(!Moment::at(1_000).due_at(400));
    }

    #[test]
    fn moments_order_by_time_and_a_delay_does_not_wrap() {
        assert!(Moment::after(0, 5) < Moment::after(0, 6));
        assert_eq!(Moment::after(u64::MAX - 1, 10).until(0), u64::MAX);
    }

    #[test]
    fn the_manual_clock_moves_both_readings_and_the_wall_alone_on_request() {
        let clock = ManualClock::new();
        clock.advance(500);
        assert_eq!((clock.mono_ms(), clock.wall_ms()), (500, 500));
        clock.set_wall(100);
        assert_eq!((clock.mono_ms(), clock.wall_ms()), (500, 100));
        clock.advance(10);
        assert_eq!((clock.mono_ms(), clock.wall_ms()), (510, 110));
    }
}
