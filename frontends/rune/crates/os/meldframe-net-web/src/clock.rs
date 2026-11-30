//! The machine's moments, on plain numbers so a native test can read them: the browser's clock
//! (`timer.rs`, wasm only) only supplies "now" and calls these with it. The point of a method that
//! takes `now` and a moment that is `self` is that the two cannot be given the wrong way round.

/// A reading of a JavaScript clock (`performance.now()` or `Date.now()`, a float) as whole milliseconds:
/// a reading that is not a finite number of at least zero (a clock the page broke) is 0.
#[cfg(any(target_arch = "wasm32", test))]
pub fn whole_ms(reading: f64) -> u64 {
    if reading.is_finite() && reading > 0.0 {
        reading as u64
    } else {
        0
    }
}

/// A point of the machine's clock: milliseconds of a clock that does not go back (`timer.rs`).
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(u64);

#[cfg(any(target_arch = "wasm32", test))]
impl Moment {
    /// The moment `now` is.
    pub fn at(now: u64) -> Moment {
        Moment(now)
    }

    /// `now + ms`.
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
    use super::{Moment, whole_ms};

    #[test]
    fn a_reading_is_whole_milliseconds_and_a_broken_one_is_zero() {
        assert_eq!(whole_ms(1_234.9), 1_234);
        assert_eq!(whole_ms(0.0), 0);
        for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0] {
            assert_eq!(whole_ms(broken), 0, "{broken}");
        }
    }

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
}
