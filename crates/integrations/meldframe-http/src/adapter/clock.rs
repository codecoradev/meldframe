//! The server clock, in milliseconds.

use std::time::{SystemTime, UNIX_EPOCH};

/// The server clock in milliseconds since the Unix epoch: 0 for a clock set before it, `u64::MAX` past the range.
pub(crate) fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::now_ms;

    #[test]
    fn the_clock_reads_milliseconds_since_the_epoch_and_does_not_go_back() {
        // 2020-01-01 and 2100-01-01 in milliseconds: seconds or microseconds would fall outside.
        let (from, to) = (1_577_836_800_000, 4_102_444_800_000);
        let first = now_ms();
        let second = now_ms();
        assert!((from..to).contains(&first), "{first}");
        assert!(second >= first, "{first} then {second}");
    }
}
