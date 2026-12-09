//! The browser's clock readings as numbers a native test can read: `performance.now()` and `Date.now()` are floats, and a page can
//! break them. The moments of the machine are `meldframe_net_core::link::Moment`.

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

#[cfg(test)]
mod tests {
    use super::whole_ms;

    #[test]
    fn a_reading_is_whole_milliseconds_and_a_broken_one_is_zero() {
        assert_eq!(whole_ms(1_234.9), 1_234);
        assert_eq!(whole_ms(0.0), 0);
        for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0] {
            assert_eq!(whole_ms(broken), 0, "{broken}");
        }
    }
}
