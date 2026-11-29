//! The pass of the scrubber that reads names: a bearer token, a header that carries a credential, and a key whose
//! name says its value is a secret.

use std::ops::Range;

use crate::scrub::REDACTED;

/// Names whose value is a secret, matched without regard to case where they end a name (`access_token`,
/// `MELDFRAME_AGENT_TOKEN`, `client_secret`) and followed at once by `=`, `:`, `=>` or `:=`. A name that only
/// contains one (`author`, `passed`) is not matched.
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
    "api-key",
    "private_key",
    "privatekey",
    "secret_key",
    "access_key",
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

/// True when `key` is a name of a secret (it ends with one of the names above, without regard to case).
pub(crate) fn names_a_secret(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SECRET_KEYS
        .iter()
        .chain(HEADER_KEYS)
        .any(|name| lower.ends_with(name))
}

pub(crate) fn ranges(text: &str) -> Vec<Range<usize>> {
    let lower = text.to_ascii_lowercase();
    let mut out = bearer(text, &lower);
    for key in HEADER_KEYS {
        out.extend(after_key(text, &lower, key, true));
    }
    for key in SECRET_KEYS {
        out.extend(after_key(text, &lower, key, false));
    }
    out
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

/// The value after `Bearer `. A hit inside the value that was read before is skipped, so each byte is read once for
/// each name.
fn bearer(text: &str, lower: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut read_to = 0;
    for (at, _) in lower.match_indices("bearer") {
        if at < read_to {
            continue;
        }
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
            read_to = end;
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

/// The values after `key` and a separator (`=`, `:`, `=>`, `:=`; an optional quote before the separator and spaces
/// around it are skipped). A value that starts with a name and a bracket (`Some("x")`, `Secret(x)`) is read inside the
/// bracket. A quoted value runs to the closing quote that no backslash escapes; a value written inside a JSON text
/// that is itself quoted (`{\"token\":\"abc\"}`) runs to the closing `\"`; a header's runs to the end of the line; any
/// other to a delimiter. A hit inside a value that was read before is skipped, so a text of nothing but hits is
/// read once.
fn after_key(text: &str, lower: &str, key: &str, header: bool) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut read_to = 0;
    for (at, _) in lower.match_indices(key) {
        if at < read_to {
            continue;
        }
        let mut i = at + key.len();
        i += quote_len(bytes, i);
        i = skip_gaps(bytes, i);
        if !matches!(bytes.get(i), Some(b'=' | b':')) {
            continue;
        }
        i += 1;
        if matches!(bytes.get(i), Some(b'>' | b'=')) {
            i += 1;
        }
        i = skip_wrappers(bytes, skip_gaps(bytes, i));
        let open = quote_len(bytes, i);
        let end = if open > 0 {
            let escaped = open == 2;
            let q = bytes[i + open - 1];
            i += open;
            closing(bytes, i, q, escaped)
        } else {
            value_end(bytes, i, header)
        };
        if end > i && !text[i..].starts_with(REDACTED) {
            out.push(i..end);
            read_to = end;
        }
    }
    out
}

fn skip_gaps(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(|b| is_gap(*b)) {
        i += 1;
    }
    i
}

/// Past up to three `Name(` or `&` openings, so `Some(Secret("x"))` is read at the `"`.
fn skip_wrappers(bytes: &[u8], mut i: usize) -> usize {
    for _ in 0..3 {
        let name = bytes[i.min(bytes.len())..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b':')
            .count();
        if name > 0 && bytes.get(i + name) == Some(&b'(') {
            i = skip_gaps(bytes, i + name + 1);
            while bytes.get(i) == Some(&b'&') {
                i += 1;
            }
        } else {
            break;
        }
    }
    i
}

/// The length of a quote at `i`: 1 for `"` or `'`, 2 for the same quote with a backslash before it (a quote inside a
/// JSON text that is itself a string), 0 when there is none.
fn quote_len(bytes: &[u8], i: usize) -> usize {
    match (bytes.get(i), bytes.get(i + 1)) {
        (Some(b'"' | b'\''), _) => 1,
        (Some(b'\\'), Some(b'"' | b'\'')) => 2,
        _ => 0,
    }
}

/// Where a quoted value ends: at the closing quote that no backslash escapes, or, for a value written inside an
/// escaped JSON text, at the first closing `\"`. An unclosed value runs to the end of the text, so nothing after it
/// is left behind.
fn closing(bytes: &[u8], from: usize, q: u8, escaped: bool) -> usize {
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if escaped && bytes.get(i + 1) == Some(&q) => return i,
            b'\\' => i += 2,
            b if b == q && !escaped => return i,
            _ => i += 1,
        }
    }
    bytes.len()
}
