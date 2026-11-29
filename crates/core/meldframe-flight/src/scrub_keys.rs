//! The pass of the scrubber that reads names: a bearer token, a header that carries a credential, and a key whose
//! name says its value is a secret.

use std::ops::Range;

use crate::scrub::{REDACTED, apply};

/// Names whose value is a secret, matched without regard to case where they end a name (`access_token`,
/// `MELDFRAME_AGENT_TOKEN`) and followed at once by `=` or `:`.
const SECRET_KEYS: &[&str] = &[
    "token",
    "tokens",
    "secret",
    "secrets",
    "password",
    "passwd",
    "apikey",
    "api_key",
    "api-key",
    "credential",
    "credentials",
];
/// Headers whose value runs to the end of the line.
const HEADER_KEYS: &[&str] = &[
    "authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "x-auth-token",
];

pub(crate) fn redact(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut ranges = bearer(text, &lower);
    for key in HEADER_KEYS {
        ranges.extend(after_key(text, &lower, key, true));
    }
    for key in SECRET_KEYS {
        ranges.extend(after_key(text, &lower, key, false));
    }
    apply(text, ranges)
}

fn is_gap(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// The characters that end a value that has no quote around it.
fn ends_value(b: u8, header: bool) -> bool {
    match b {
        b'"' | b'\'' | b'\\' | b'\n' | b'\r' => true,
        b' ' | b'\t' | b',' | b';' | b'&' | b'}' | b')' | b']' => !header,
        _ => false,
    }
}

/// The value after `Bearer `.
fn bearer(text: &str, lower: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for (at, _) in lower.match_indices("bearer") {
        let mut i = at + "bearer".len();
        if !bytes.get(i).is_some_and(|b| is_gap(*b)) {
            continue;
        }
        while bytes.get(i).is_some_and(|b| is_gap(*b)) {
            i += 1;
        }
        let end = value_end(bytes, i, false);
        if end > i && !text[i..].starts_with(REDACTED) {
            out.push(i..end);
        }
    }
    out
}

fn value_end(bytes: &[u8], from: usize, header: bool) -> usize {
    let mut i = from;
    while i < bytes.len() && !ends_value(bytes[i], header) {
        i += 1;
    }
    i
}

/// The values after `key` and a `=` or `:` (an optional quote before the separator and spaces around it are
/// skipped). A quoted value runs to the closing quote; a header's to the end of the line; any other to a delimiter.
fn after_key(text: &str, lower: &str, key: &str, header: bool) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for (at, _) in lower.match_indices(key) {
        let mut i = at + key.len();
        if matches!(bytes.get(i), Some(b'"' | b'\'')) {
            i += 1;
        }
        while bytes.get(i).is_some_and(|b| is_gap(*b)) {
            i += 1;
        }
        if !matches!(bytes.get(i), Some(b'=' | b':')) {
            continue;
        }
        i += 1;
        while bytes.get(i).is_some_and(|b| is_gap(*b)) {
            i += 1;
        }
        let end = match bytes.get(i) {
            Some(q @ (b'"' | b'\'')) => {
                i += 1;
                bytes[i..]
                    .iter()
                    .position(|b| b == q)
                    .map_or(bytes.len(), |n| i + n)
            }
            _ => value_end(bytes, i, header),
        };
        if end > i && !text[i..].starts_with(REDACTED) {
            out.push(i..end);
        }
    }
    out
}
