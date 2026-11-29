//! The pass of the scrubber that reads shapes: a run of characters that looks like a token whatever came before it.

use crate::scrub::{REDACTED, apply};

/// A run of at least this many letters and digits (both present) is taken for a token.
const MIN_SHAPE: usize = 24;
/// A run of this many hexadecimal digits is taken for a token or a hash of one.
const MIN_HEX: usize = 32;
/// Well-known starts of a credential: the prefix and the shortest whole run.
const PREFIXES: &[(&str, usize)] = &[
    ("mf_", 16),
    ("sk-", 16),
    ("ghp_", 16),
    ("gho_", 16),
    ("github_pat_", 20),
    ("xoxb-", 16),
    ("xoxp-", 16),
    ("akia", 16),
    ("eyj", 20),
];

/// `=` is not part of a run: `name=ghp_...` is a key and a token, and the prefix rules must see the token at its start.
/// The padding of a base64 text is added to a run that is taken (see `redact`).
fn is_run_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+')
}

pub(crate) fn redact(text: &str) -> String {
    let mut ranges = Vec::new();
    let mut start = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (start, is_run_char(c)) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                let mut end = i;
                // A JSON web token is three runs joined by dots; the ranges that its parts make overlap and join.
                if text[s..].starts_with("eyJ") {
                    end = text[s..]
                        .find(|c: char| !(is_run_char(c) || c == '.'))
                        .map_or(text.len(), |n| s + n);
                }
                if shaped(&text[s..end]) {
                    // The padding that ends a base64 text goes with it.
                    let pad = text[end..].bytes().take_while(|b| *b == b'=').count();
                    ranges.push(s..end + pad);
                }
                start = None;
            }
            _ => {}
        }
    }
    apply(text, ranges)
}

fn shaped(run: &str) -> bool {
    if run == REDACTED {
        return false;
    }
    let lower = run.to_ascii_lowercase();
    if PREFIXES
        .iter()
        .any(|(p, min)| lower.starts_with(p) && run.len() >= *min)
    {
        return true;
    }
    let letters = run.chars().any(|c| c.is_ascii_alphabetic());
    let digits = run.chars().any(|c| c.is_ascii_digit());
    (run.len() >= MIN_SHAPE && letters && digits)
        || (run.len() >= MIN_HEX && run.chars().all(|c| c.is_ascii_hexdigit()))
}
