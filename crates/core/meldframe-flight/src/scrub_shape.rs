//! The pass of the scrubber that reads shapes: a run of characters that looks like a token whatever came before it.
//!
//! One walk over the text: each maximal span of token characters, `/` and `.` is read once.

use std::ops::Range;

/// A piece of at least this many letters and digits (both present) is taken for a token.
const MIN_SHAPE: usize = 24;
/// A piece of this many hexadecimal digits is taken for a token or a hash of one.
const MIN_HEX: usize = 32;
/// A span of pieces joined by `/` or `.` (standard base64, a dotted token) counts as a token when its letters and
/// digits together are this many, with a capital, a small letter and a digit: a path or a version has no such mix.
const MIN_JOINED: usize = 32;
/// A span longer than this is taken whole, with no reading: no name, path or word has this many token characters in a
/// row, and the walk must not cost more than the text.
const MAX_SPAN: usize = 8 * 1024;
/// Well-known starts of a credential: the prefix and the shortest whole piece.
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

/// `=` is not part of a span: `name=ghp_...` is a key and a token, and the prefix rules must see the token at its start.
/// The padding of a base64 text is added to a span that is taken.
fn is_span_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'/' | b'.')
}

fn is_separator(b: u8) -> bool {
    matches!(b, b'/' | b'.')
}

/// Every rule.
pub(crate) fn ranges(text: &str) -> Vec<Range<usize>> {
    read(text, true)
}

/// Every rule but the two that take a plain run of letters and digits for a token (24 or more of both kinds, and the
/// mix of a joined span): for a value of a fixed form that the program wrote, such as a run id or a platform, which is
/// 24 letters and digits and no token. A prefix of a credential, a long hexadecimal run, a web token and a span over
/// the cap are still taken.
pub(crate) fn ranges_known_form(text: &str) -> Vec<Range<usize>> {
    read(text, false)
}

fn read(text: &str, plain: bool) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !is_span_byte(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_span_byte(bytes[i]) {
            i += 1;
        }
        span(text, start..i, plain, &mut out);
    }
    out
}

/// Reads one span: `range` is a maximal run of span bytes.
fn span(text: &str, range: Range<usize>, plain: bool, out: &mut Vec<Range<usize>>) {
    let bytes = text.as_bytes();
    let pad = |end: usize| bytes[end..].iter().take_while(|b| **b == b'=').count();
    if range.len() > MAX_SPAN {
        out.push(range.start..range.end + pad(range.end));
        return;
    }
    let inner = &text[range.clone()];
    let lead = inner.bytes().take_while(|b| is_separator(*b)).count();
    let tail = inner.bytes().rev().take_while(|b| is_separator(*b)).count();
    if lead + tail >= inner.len() {
        return;
    }
    let (start, end) = (range.start + lead, range.end - tail);
    let trimmed = &text[start..end];
    // A JSON web token is three pieces joined by dots.
    if has_prefix(trimmed, "eyj") && trimmed.len() >= 20 {
        out.push(start..end + if tail == 0 { pad(end) } else { 0 });
        return;
    }
    let mut pieces = 0;
    let mut at = start;
    for piece in trimmed.split(['/', '.']) {
        if !piece.is_empty() {
            pieces += 1;
            let end = at + piece.len();
            if shaped(piece, plain) {
                out.push(at..end + if end == range.end { pad(end) } else { 0 });
            } else if let Some(p) = prefix_inside(piece) {
                out.push(at + p..end + if end == range.end { pad(end) } else { 0 });
            }
        }
        at += piece.len() + 1;
    }
    if plain && pieces > 1 && joined(trimmed) {
        out.push(start..end + if tail == 0 { pad(end) } else { 0 });
    }
}

/// Where a prefix of a credential starts inside a piece, after a `-` or a `_` (`x-mf_dev_...`, `my-ghp_...`), if one does.
fn prefix_inside(piece: &str) -> Option<usize> {
    let bytes = piece.as_bytes();
    (1..bytes.len()).find(|&p| {
        matches!(bytes[p - 1], b'-' | b'_')
            && PREFIXES
                .iter()
                .any(|(prefix, min)| has_prefix(&piece[p..], prefix) && piece.len() - p >= *min)
    })
}

fn has_prefix(s: &str, prefix: &str) -> bool {
    s.as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn shaped(piece: &str, plain: bool) -> bool {
    if PREFIXES
        .iter()
        .any(|(p, min)| has_prefix(piece, p) && piece.len() >= *min)
    {
        return true;
    }
    let letters = piece.bytes().any(|b| b.is_ascii_alphabetic());
    let digits = piece.bytes().any(|b| b.is_ascii_digit());
    (plain && piece.len() >= MIN_SHAPE && letters && digits)
        || (piece.len() >= MIN_HEX && piece.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The letters and digits of a span of several pieces, counted together.
fn joined(span: &str) -> bool {
    let (mut len, mut upper, mut lower, mut digit) = (0, false, false, false);
    for b in span.bytes().filter(|b| b.is_ascii_alphanumeric()) {
        len += 1;
        upper |= b.is_ascii_uppercase();
        lower |= b.is_ascii_lowercase();
        digit |= b.is_ascii_digit();
    }
    len >= MIN_JOINED && upper && lower && digit
}
