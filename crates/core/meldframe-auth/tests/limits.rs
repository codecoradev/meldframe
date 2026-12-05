//! `SessionLimits::live` at its exact instants (ADR-0022, slice 7b): the one reading of the limits that the
//! authenticator and the identity store both judge a session by.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::SessionLimits;

const LIMITS: SessionLimits = SessionLimits {
    idle_ms: 1_000,
    absolute_ms: 10_000,
};

#[test]
fn the_idle_limit_is_reached_at_the_instant_and_not_a_millisecond_before() {
    assert!(LIMITS.live(1_999, 0, 1_000));
    assert!(!LIMITS.live(2_000, 0, 1_000));
    assert!(!LIMITS.live(2_001, 0, 1_000));
}

#[test]
fn the_absolute_limit_is_reached_at_the_instant_whatever_the_use() {
    assert!(LIMITS.live(9_999, 0, 9_500));
    assert!(!LIMITS.live(10_000, 0, 9_999));
}

#[test]
fn a_time_ahead_of_the_clock_is_live_within_the_skew_and_not_beyond() {
    let skew = SessionLimits::SKEW_MS;
    assert!(LIMITS.live(1_000, 1_000 + skew, 1_000));
    assert!(!LIMITS.live(1_000, 1_001 + skew, 1_000));
    assert!(LIMITS.live(1_000, 1_000, 1_000 + skew));
    assert!(!LIMITS.live(1_000, 1_000, 1_001 + skew));
}

#[test]
fn the_largest_times_do_not_overflow() {
    assert!(!LIMITS.live(u64::MAX, 0, 0));
    assert!(!LIMITS.live(0, u64::MAX, 0));
    assert!(!LIMITS.live(0, 0, u64::MAX));
    assert!(LIMITS.live(u64::MAX, u64::MAX, u64::MAX));
}

#[test]
fn a_session_that_began_and_was_used_in_the_same_millisecond_is_live_for_both_limits() {
    assert!(LIMITS.live(5_000, 5_000, 5_000));
    assert!(LIMITS.live(5_999, 5_000, 5_000));
    assert!(!LIMITS.live(6_000, 5_000, 5_000));
}
