//! The scrubber for a line of JSON: it scrubs the string values one by one and never touches the structure or the keys.
//!
//! What comes out parses. The bundle reads its files through this, and not through [`Scrubber::scrub`] on the raw line, which
//! reads `}` and `,` and a closing quote as parts of a value.

use serde_json::Value;

use crate::marker::REDACTED;
use crate::scrub::Scrubber;
use crate::scrub_keys::{Secret, secret_name};

/// How deep a line may nest: a deeper one is refused (it is not a line the recorder writes, and it is the cost of the
/// walk that is bounded).
const MAX_DEPTH: usize = 16;
/// A run of this many digits in a line that holds a float: the line may hold an integer that `serde_json` would write
/// back as a float, which changes it.
const BIG_INTEGER_DIGITS: usize = 17;

impl Scrubber {
    /// `line` as JSON with each string value scrubbed, or `None` when it is not one JSON value, nests deeper than 16
    /// levels, or holds an integer that would not survive being read and written again (see below), so the caller can
    /// leave it out.
    ///
    /// - Everything under a key that names a secret (`token`, `client_secret`, `Cookie`) is replaced whole: a string,
    ///   and each string of a list or an object there, whatever the nested keys are called. A number there is replaced
    ///   by the marker (a string, so the line is still JSON) when the name is singular (`password`, `token`, `pwd`, a
    ///   PIN is a secret), and kept when it is a plural that reads as a count (`tokens`, `secrets`, `credentials`).
    /// - `keep(key, value)` is asked for each other string with its innermost key (the key of the array, for an element
    ///   of one): a value it accepts is scrubbed with [`Scrubber::scrub_known_form`], which does not take any 24 letters
    ///   and digits for a token. It is for the values of a closed list of fields that the program wrote and checked
    ///   (a run id, a platform), which that rule would take for tokens; a prefix of a credential in one still goes.
    /// - Every other number, boolean and null, and every key, is untouched. The keys are not read at all (a key that is
    ///   itself a secret is outside what this does).
    /// - `serde_json` reads an integer above 64 bits as a float and writes it back as one, which is another number. A
    ///   line with such a number is refused (`None`), never rewritten: the check is a run of 17 digits in a line that
    ///   holds a float.
    /// - The key order is the order of `serde_json`'s map (sorted), which is the order the recorder writes.
    pub fn scrub_json_line(&self, line: &str, keep: &dyn Fn(&str, &str) -> bool) -> Option<String> {
        let mut value: Value = serde_json::from_str(line).ok()?;
        if has_float(&value) && has_digit_run(line, BIG_INTEGER_DIGITS) {
            return None;
        }
        if !self.walk(&mut value, "", keep, 0) {
            return None;
        }
        Some(value.to_string())
    }

    /// False when the value nests too deep.
    fn walk(
        &self,
        value: &mut Value,
        key: &str,
        keep: &dyn Fn(&str, &str) -> bool,
        depth: usize,
    ) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        match value {
            Value::String(s) => {
                *s = if keep(key, s) {
                    self.scrub_known_form(s)
                } else {
                    self.scrub(s)
                };
            }
            Value::Array(items) => {
                for item in items {
                    if !self.walk(item, key, keep, depth + 1) {
                        return false;
                    }
                }
            }
            Value::Object(map) => {
                for (k, v) in map.iter_mut() {
                    let ok = match secret_name(k) {
                        // The whole value goes, whatever it holds: a list or an object under such a name is secret
                        // in each of its strings, and a short value has no shape that would give it away.
                        Some(kind) => redact(v, kind, depth + 1),
                        None => self.walk(v, k, keep, depth + 1),
                    };
                    if !ok {
                        return false;
                    }
                }
            }
            _ => {}
        }
        true
    }
}

/// Every string in `value`, at any depth, becomes the marker, and so does every number when `kind` is a single secret;
/// booleans, nulls, structure and keys stay. False when the value nests too deep.
fn redact(value: &mut Value, kind: Secret, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    match value {
        Value::String(s) => *s = REDACTED.to_owned(),
        Value::Number(_) if kind == Secret::Single => *value = Value::String(REDACTED.to_owned()),
        Value::Array(items) => {
            return items.iter_mut().all(|item| redact(item, kind, depth + 1));
        }
        Value::Object(map) => {
            return map.values_mut().all(|v| redact(v, kind, depth + 1));
        }
        _ => {}
    }
    true
}

/// True when a number in `value` is read as a float.
fn has_float(value: &Value) -> bool {
    match value {
        Value::Number(n) => n.is_f64(),
        Value::Array(items) => items.iter().any(has_float),
        Value::Object(map) => map.values().any(has_float),
        _ => false,
    }
}

/// True when `text` has `n` ASCII digits in a row.
fn has_digit_run(text: &str, n: usize) -> bool {
    let mut run = 0;
    for b in text.bytes() {
        run = if b.is_ascii_digit() { run + 1 } else { 0 };
        if run >= n {
            return true;
        }
    }
    false
}
