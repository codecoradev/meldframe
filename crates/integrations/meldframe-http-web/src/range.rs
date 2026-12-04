//! The `Range` header of a request for a file: one byte range, or nothing.

/// What the header asks for, given the length of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// No range, or one this server does not honour (another unit, several ranges, a header that does not parse): the
    /// whole file, as the standard allows for a `Range` it ignores.
    Whole,
    /// The bytes `start..=end`, both inside the file.
    Part { start: u64, end: u64 },
    /// A range that starts at or past the end of the file (or any range of an empty file): 416.
    Unsatisfiable,
}

/// Reads a `Range` header value for a file of `len` bytes. Only a single `bytes=` range is honoured: `a-b`, `a-` and the
/// suffix form `-n`. A range that ends past the file is cut to its last byte.
pub fn parse(value: &str, len: u64) -> Asked {
    let Some(spec) = value.trim().strip_prefix("bytes=") else {
        return Asked::Whole;
    };
    if spec.contains(',') {
        return Asked::Whole;
    }
    let Some((first, last)) = spec.trim().split_once('-') else {
        return Asked::Whole;
    };
    let (first, last) = (first.trim(), last.trim());
    let number = |s: &str| -> Option<u64> {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    };
    match (first.is_empty(), last.is_empty()) {
        (true, true) => Asked::Whole,
        // `-n`: the last n bytes.
        (true, false) => match number(last) {
            None => Asked::Whole,
            Some(0) => Asked::Unsatisfiable,
            Some(_) if len == 0 => Asked::Unsatisfiable,
            Some(n) => Asked::Part {
                start: len.saturating_sub(n),
                end: len - 1,
            },
        },
        (false, _) => {
            let Some(start) = number(first) else {
                return Asked::Whole;
            };
            let end = if last.is_empty() {
                None
            } else {
                match number(last) {
                    Some(e) => Some(e),
                    None => return Asked::Whole,
                }
            };
            if end.is_some_and(|e| e < start) {
                // `5-3` is not a range at all: ignored, not unsatisfiable.
                return Asked::Whole;
            }
            if start >= len {
                return Asked::Unsatisfiable;
            }
            Asked::Part {
                start,
                end: end.map_or(len - 1, |e| e.min(len - 1)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(start: u64, end: u64) -> Asked {
        Asked::Part { start, end }
    }

    #[test]
    fn the_three_forms() {
        assert_eq!(parse("bytes=0-3", 10), part(0, 3));
        assert_eq!(parse("bytes=4-", 10), part(4, 9));
        assert_eq!(parse("bytes=-3", 10), part(7, 9));
        assert_eq!(parse("bytes=0-0", 10), part(0, 0));
        assert_eq!(parse("bytes=9-9", 10), part(9, 9));
    }

    #[test]
    fn an_end_past_the_file_is_cut() {
        assert_eq!(parse("bytes=5-99999999999", 10), part(5, 9));
        assert_eq!(parse("bytes=-99", 10), part(0, 9));
    }

    #[test]
    fn a_start_past_the_end_cannot_be_met() {
        assert_eq!(parse("bytes=10-", 10), Asked::Unsatisfiable);
        assert_eq!(parse("bytes=10-12", 10), Asked::Unsatisfiable);
        assert_eq!(parse("bytes=-0", 10), Asked::Unsatisfiable);
        assert_eq!(parse("bytes=0-", 0), Asked::Unsatisfiable);
        assert_eq!(parse("bytes=-5", 0), Asked::Unsatisfiable);
    }

    #[test]
    fn what_is_not_understood_is_the_whole_file() {
        for odd in [
            "",
            "bytes",
            "bytes=",
            "bytes=-",
            "bytes=0-3,5-6",
            "bytes=a-b",
            "bytes=1-b",
            "bytes=a-1",
            "bytes=5-3",
            "items=0-3",
            "bytes=+1-3",
            "bytes=0x1-3",
            "bytes=1 2-3",
            "bytes=-+3",
            "bytes=99999999999999999999999-",
            "BYTES=0-3",
        ] {
            assert_eq!(parse(odd, 10), Asked::Whole, "{odd:?}");
        }
    }

    #[test]
    fn spaces_around_the_numbers_are_tolerated() {
        assert_eq!(parse(" bytes=0-3 ", 10), part(0, 3));
        assert_eq!(parse("bytes= 0 - 3 ", 10), part(0, 3));
    }
}
