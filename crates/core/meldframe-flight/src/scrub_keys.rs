//! The pass of the scrubber that reads names: a bearer token, a header that carries a credential, and a key whose name says its value is a secret.
//!
//! The value itself is read by [`take_value`], in one place.

use std::ops::Range;

use crate::marker::REDACTED;
use crate::scrub_value::{Quote, is_gap, quote_at, take_value};

/// Names whose value is a secret, matched without regard to case where they end a name (`access_token`,
/// `MELDFRAME_AGENT_TOKEN`, `client_secret`) and followed at once by `=`, `:`, `=>` or `:=` (also by `>` in
/// `<password>x</password>`, and by spaces after `--token`). A name that only contains one (`author`, `passed`) is not
/// matched.
const SECRET_KEYS: &[&str] = &[
    "token",
    "tokens",
    "secret",
    "secrets",
    "password",
    "passwd",
    "pass",
    "passphrase",
    "pwd",
    "auth",
    "session",
    "sessionid",
    "session_id",
    "apikey",
    "api_key",
    "private_key",
    "privatekey",
    "secret_key",
    "access_key",
    "credential",
    "credentials",
];
/// The names above that read as a count when a number stands under them (`tokens: 12` is how many, not a token).
const COUNTS: &[&str] = &["tokens", "secrets", "credentials"];
/// Headers, whose value runs to the end of the line.
const HEADER_KEYS: &[&str] = &[
    "authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "api-key",
    "x-auth-token",
];

/// What a name of a secret holds when it has a number as its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Secret {
    /// A secret: a number there is one (a PIN, a numeric password).
    Single,
    /// A count of secrets: a number there is a count and stays.
    Count,
}

/// Whether `key` ends with a name of a secret, without regard to case.
pub(crate) fn secret_name(key: &str) -> Option<Secret> {
    let lower = key.to_ascii_lowercase();
    if !SECRET_KEYS
        .iter()
        .chain(HEADER_KEYS)
        .any(|n| lower.ends_with(n))
    {
        return None;
    }
    Some(if COUNTS.iter().any(|n| lower.ends_with(n)) {
        Secret::Count
    } else {
        Secret::Single
    })
}

pub(crate) fn ranges(text: &str) -> Vec<Range<usize>> {
    let lower = text.to_ascii_lowercase();
    let mut out = bearer(text, &lower);
    for key in HEADER_KEYS {
        after_key(text, &lower, key, true, &mut out);
    }
    for key in SECRET_KEYS {
        after_key(text, &lower, key, false, &mut out);
    }
    out
}

/// The value after `Bearer `. A hit inside the value that was read before is skipped, so each byte is read once.
fn bearer(text: &str, lower: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut read_to = 0;
    for (at, _) in lower.match_indices("bearer") {
        let from = at + "bearer".len();
        if at < read_to || !bytes.get(from).is_some_and(|b| is_gap(*b)) {
            continue;
        }
        let value = take_value(bytes, from, false);
        read_to = value.end.max(read_to);
        keep(text, value, &mut out);
    }
    out
}

/// Adds `value` when it holds something that is not the marker.
fn keep(text: &str, value: Range<usize>, out: &mut Vec<Range<usize>>) {
    if value.start < value.end && &text[value.clone()] != REDACTED {
        out.push(value);
    }
}

/// The values after `key`. A hit inside a value that was read before is skipped, also when that value was the marker,
/// so a text of nothing but hits is read once for each name.
fn after_key(text: &str, lower: &str, key: &str, header: bool, out: &mut Vec<Range<usize>>) {
    let bytes = text.as_bytes();
    let mut read_to = 0;
    for (at, _) in lower.match_indices(key) {
        if at < read_to {
            continue;
        }
        let Some(value) = value_after(bytes, at, key.len(), header) else {
            continue;
        };
        read_to = value.end.max(read_to);
        keep(text, value, out);
    }
}

/// The value of the name that stands at `at`, if a separator follows it: `=`, `:`, `=>`, `:=`; a comma after a quoted
/// header name (`("authorization", "x")`); `>` in `<password>x</password>`; or spaces after `--token`.
fn value_after(bytes: &[u8], at: usize, len: usize, header: bool) -> Option<Range<usize>> {
    let mut i = at + len;
    let quoted_key: Option<Quote> = quote_at(bytes, i);
    i += quoted_key.map_or(0, Quote::len);
    if at > 0 && bytes[at - 1] == b'<' && bytes.get(i) == Some(&b'>') {
        let end = bytes[i + 1..]
            .iter()
            .position(|b| matches!(b, b'<' | b'\n' | b'\r'))
            .map_or(bytes.len(), |n| i + 1 + n);
        return Some(i + 1..end);
    }
    let after_key = i;
    while bytes.get(i).is_some_and(|b| is_gap(*b)) {
        i += 1;
    }
    let flag = at >= 2 && &bytes[at - 2..at] == b"--";
    match bytes.get(i) {
        Some(b'=' | b':') => {
            i += 1;
            if matches!(bytes.get(i), Some(b'>' | b'=')) {
                i += 1;
            }
        }
        Some(b',') if header && quoted_key.is_some() => i += 1,
        Some(_) if flag && i > after_key => {
            // A flag of a command line takes its value after a space, and what follows it is not the rest of a line.
            return Some(take_value(bytes, i, false));
        }
        _ => return None,
    }
    Some(take_value(bytes, i, header))
}
