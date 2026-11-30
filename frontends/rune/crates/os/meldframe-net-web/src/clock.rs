//! The arithmetic of the machine's clock, on plain numbers so a native test can read it: the
//! browser's `Moment` (`timer.rs`, wasm only) only supplies "now".

/// How far `at` is from `now`, in milliseconds (`0` when it is due or past).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn ms_until(at: u64, now: u64) -> u64 {
    at.saturating_sub(now)
}

#[cfg(test)]
mod tests {
    use super::ms_until;

    #[test]
    fn a_moment_in_the_future_is_that_far_away() {
        assert_eq!(ms_until(1_000, 400), 600);
    }

    #[test]
    fn a_moment_that_is_due_or_past_is_zero_away() {
        assert_eq!(ms_until(400, 400), 0);
        assert_eq!(ms_until(400, 1_000), 0);
    }
}
