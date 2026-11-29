//! The scrubber for a line of JSON: the string values are scrubbed one by one and the structure and the keys are
//! never touched, so what comes out parses. The bundle reads its files through this, and not through [`Scrubber::scrub`]
//! on the raw line, which reads `}` and `,` and a closing quote as parts of a value.

use serde_json::Value;

use crate::scrub::{REDACTED, Scrubber};
use crate::scrub_keys::names_a_secret;

/// How deep a line may nest: a deeper one is refused (it is not a line the recorder writes, and it is the cost of the
/// walk that is bounded).
const MAX_DEPTH: usize = 16;

impl Scrubber {
    /// `line` as JSON with each string value scrubbed, or `None` when it is not one JSON value (or nests deeper than
    /// 16 levels), so the caller can leave it out.
    ///
    /// - A string under a key that names a secret (`token`, `client_secret`, `Cookie`) is replaced whole.
    /// - `keep(key, value)` is asked for each other string with its innermost key (the key of the array, for an element
    ///   of one): a value it accepts is scrubbed with [`Scrubber::scrub_known_form`], which does not take any 24 letters
    ///   and digits for a token. It is for the values of a closed list of fields that the program wrote and checked
    ///   (a run id, a platform), which that rule would take for tokens; a prefix of a credential in one still goes.
    /// - A number, a boolean, a null and every key are untouched: a count under a key named `secrets` stays a count. The
    ///   keys are not read at all (a key that is itself a secret is outside what this does).
    /// - The key order is the order of `serde_json`'s map (sorted), which is the order the recorder writes.
    pub fn scrub_json_line(&self, line: &str, keep: &dyn Fn(&str, &str) -> bool) -> Option<String> {
        let mut value: Value = serde_json::from_str(line).ok()?;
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
                    if names_a_secret(k) && v.is_string() {
                        *v = Value::String(REDACTED.to_owned());
                    } else if !self.walk(v, k, keep, depth + 1) {
                        return false;
                    }
                }
            }
            _ => {}
        }
        true
    }
}
