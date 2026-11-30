//! `take_value`: the one reader of what stands after a name that says it is a secret.
//!
//! Every shape of value is handled here, so the passes that find the names do not each grow a reader of their own.

use std::ops::Range;

/// What a removed secret is replaced by. It holds no character that a JSON string or a URL treats as a delimiter, so a
/// scrubbed line is still the line it was. It is defined here, where the passes that find a value share it, and
/// `scrub::REDACTED` is the same constant, so that no pass has to import the module that calls them.
pub const REDACTED: &str = "[redacted]";

/// The longest group (`(..)`, `[..]`, `{..}`) that is taken whole, in bytes: a longer one is cut here.
pub(crate) const MAX_GROUP: usize = 4096;
/// How many groups may be open inside each other: a deeper one is cut where the limit is passed.
pub(crate) const MAX_GROUP_DEPTH: usize = 16;

pub(crate) fn is_gap(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

fn is_newline(b: u8) -> bool {
    b == b'\n' || b == b'\r'
}

/// The bytes that end a value with no quote around it. Whether one of them was meant to be part of the value (a comma
/// in a password) cannot be told: that is a limit of the scrubber.
fn ends_unquoted(b: u8) -> bool {
    matches!(
        b,
        b'"' | b'\''
            | b'\\'
            | b'\n'
            | b'\r'
            | b' '
            | b'\t'
            | b','
            | b';'
            | b'&'
            | b'}'
            | b')'
            | b']'
            | b'<'
    )
}

/// A quote as it can stand in a text: the quote itself, and the backslashes before it when the text is a string inside
/// a string (`\"` once, `\\\"` twice).
#[derive(Clone, Copy)]
pub(crate) struct Quote {
    q: u8,
    run: usize,
}

impl Quote {
    /// The bytes it takes.
    pub(crate) fn len(self) -> usize {
        self.run + 1
    }
}

/// The quote at `i`, with the backslashes in front of it (none, one, three or seven).
pub(crate) fn quote_at(bytes: &[u8], i: usize) -> Option<Quote> {
    let run = bytes[i.min(bytes.len())..]
        .iter()
        .take_while(|b| **b == b'\\')
        .count();
    match bytes.get(i + run) {
        Some(q @ (b'"' | b'\'')) if matches!(run, 0 | 1 | 3 | 7) => Some(Quote { q: *q, run }),
        _ => None,
    }
}

/// The range of the value that starts at `from` or after the spaces (and, unless `header`, the line breaks) that
/// follow it; empty when there is none.
///
/// - A quoted value is the text inside the quotes: up to the closing quote that no backslash escapes, or, inside a
///   string that is itself quoted (`{\"token\":\"a\\\"b\"}`), up to the quote with as many backslashes as the opening
///   one had. A quote that is never closed runs to the end of the text.
/// - A group (`[..]`, `{..}`, `(..)`), also after a name (`Some("x")`, `Secret { inner: "x" }`, to any depth up to
///   [`MAX_GROUP_DEPTH`]), is taken whole, with its brackets, up to [`MAX_GROUP`] bytes.
/// - The marker, and what sticks to it, is one value (so `[redacted]hunter2pw` is not taken for a marker).
/// - In a `header`, anything that is not quoted runs to the end of the line, quoted parts of a cookie included, and
///   ends before a quote that closes a string around it.
/// - Anything else runs to a delimiter ([`ends_unquoted`]).
pub(crate) fn take_value(bytes: &[u8], from: usize, header: bool) -> Range<usize> {
    let mut i = from;
    while i < bytes.len() && (is_gap(bytes[i]) || (!header && is_newline(bytes[i]))) {
        i += 1;
    }
    let start = i;
    if i >= bytes.len() {
        return start..start;
    }
    if let Some(quote) = quote_at(bytes, i) {
        let inner = i + quote.len();
        return inner..closing(bytes, inner, quote);
    }
    if header {
        return start..header_end(bytes, start);
    }
    if bytes[i..].starts_with(REDACTED.as_bytes()) {
        let mut end = i + REDACTED.len();
        while end < bytes.len() && !ends_unquoted(bytes[end]) {
            end += 1;
        }
        return start..end;
    }
    if matches!(bytes[i], b'[' | b'{' | b'(') {
        return start..group_end(bytes, i);
    }
    let name = bytes[i..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b':')
        .count();
    let after = i + name;
    if name > 0 && bytes.get(after) == Some(&b'(') {
        return start..group_end(bytes, after);
    }
    if name > 0 && bytes.get(after) == Some(&b' ') && bytes.get(after + 1) == Some(&b'{') {
        return start..group_end(bytes, after + 1);
    }
    let mut end = i;
    while end < bytes.len() && !ends_unquoted(bytes[end]) {
        end += 1;
    }
    start..end
}

/// Where the text of a quoted value ends (the position of the closing quote, or of its backslashes).
fn closing(bytes: &[u8], from: usize, quote: Quote) -> usize {
    let mut i = from;
    if quote.run == 0 {
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b if b == quote.q => return i,
                _ => i += 1,
            }
        }
        return bytes.len();
    }
    // Inside a string that is quoted itself, the closing quote has exactly as many backslashes as the opening one; a
    // quote with more is an escaped quote of the inner text.
    let mut run = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => run += 1,
            b if b == quote.q && run == quote.run => return i - run,
            _ => run = 0,
        }
        i += 1;
    }
    bytes.len()
}

/// The end of a header value that is not quoted: the end of the line, less the spaces before it, and before a quote or
/// a backslash that does not belong to a quoted part of the value (a quote after `=` opens one, as in `sid="x"`).
fn header_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    let mut open: Option<u8> = None;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' | b'\r' => break,
            q @ (b'"' | b'\'') => {
                if open == Some(q) {
                    open = None;
                } else if open.is_none() && i > start && bytes[i - 1] == b'=' {
                    open = Some(q);
                } else if open.is_none() {
                    break;
                }
            }
            b'\\' if open.is_none() => break,
            b'\\' => i += 1,
            _ => {}
        }
        i += 1;
    }
    let mut end = i.min(bytes.len());
    while end > start && is_gap(bytes[end - 1]) {
        end -= 1;
    }
    end
}

/// The end of the group that opens at `open`: after its closing bracket, or, for one that is not closed, is deeper than
/// [`MAX_GROUP_DEPTH`] or longer than [`MAX_GROUP`], where the limit is passed (on a character boundary). Strings inside
/// it are skipped, so a bracket inside a quoted text does not count.
fn group_end(bytes: &[u8], open: usize) -> usize {
    let limit = (open + MAX_GROUP).min(bytes.len());
    let mut depth = 0usize;
    let mut i = open;
    while i < limit {
        match bytes[i] {
            b'[' | b'{' | b'(' => {
                depth += 1;
                if depth > MAX_GROUP_DEPTH {
                    return boundary(bytes, i);
                }
            }
            b']' | b'}' | b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            b'"' => {
                i += 1;
                while i < limit && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'\\' => i += 1,
            _ => {}
        }
        i += 1;
    }
    boundary(bytes, limit)
}

/// `i`, or the next position that starts a character.
fn boundary(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && (bytes[i] & 0xC0) == 0x80 {
        i += 1;
    }
    i.min(bytes.len())
}
