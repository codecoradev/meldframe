//! JSON that no reader can read two ways: one object, and no member name twice at any depth (the rule of the JSON
//! reader of `meldframe-oidc`).
//!
//! `serde_json` keeps the last of two members with one name and says nothing, so a body or
//! a token payload that repeats a name is refused here and not read as the last one says.

use serde_json::{Map, Value};
use std::collections::HashSet;

/// The one object in `bytes`, or `None` when the text is anything else or repeats a member name.
pub(crate) fn object(bytes: &[u8]) -> Option<Map<String, Value>> {
    let text = std::str::from_utf8(bytes).ok()?;
    match serde_json::from_str::<Value>(text).ok()? {
        Value::Object(members) if !repeats(text) => Some(members),
        _ => None,
    }
}

/// Whether the JSON `text`, which is already known to be valid, has an object with a name twice. A name is compared
/// as the text it decodes to, so `"sid"` and `"sid"` are one name.
fn repeats(text: &str) -> bool {
    let bytes = text.as_bytes();
    // One entry for each open container: the names seen so far for an object, `None` for an array.
    let mut open: Vec<Option<HashSet<String>>> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => open.push(Some(HashSet::new())),
            b'[' => open.push(None),
            b'}' | b']' => {
                open.pop();
            }
            b'"' => {
                let start = i;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
                let after = text[i + 1..].trim_start();
                if let (true, Some(Some(names))) = (after.starts_with(':'), open.last_mut()) {
                    let name: String = serde_json::from_str(&text[start..=i]).unwrap_or_default();
                    if !names.insert(name) {
                        return true;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::object;

    #[test]
    fn an_object_with_each_name_once_is_read() {
        let members = object(br#"{"a":1,"b":{"a":2},"c":[{"a":3},{"a":4}]}"#).unwrap();
        assert_eq!(members.len(), 3);
        assert!(object(b"{}").is_some());
        assert!(
            object(br#"{"a":"x:y","b":"{\"a\":1,\"a\":2}"}"#).is_some(),
            "names inside strings are not names"
        );
    }

    #[test]
    fn a_name_twice_at_any_depth_or_spelled_with_an_escape_is_refused() {
        for text in [
            r#"{"a":1,"a":2}"#,
            r#"{"a":1,"b":{"c":1,"c":2}}"#,
            r#"{"b":[{"c":1,"c":2}]}"#,
            r#"{"b":[1],"a":1,"a":2}"#,
            r#"{"b":{},"a":1,"a":2}"#,
            r#"{"a":1,"a":2}"#,
            r#"{ "a" : 1 , "a" : 2 }"#,
        ] {
            assert!(object(text.as_bytes()).is_none(), "{text}");
        }
    }

    #[test]
    fn what_is_not_one_object_is_refused() {
        for text in [
            "",
            "[]",
            "1",
            "\"a\"",
            "{",
            r#"{"a":1} {"b":2}"#,
            r#"{"a":1,}"#,
        ] {
            assert!(object(text.as_bytes()).is_none(), "{text}");
        }
        assert!(object(&[0xff, 0xfe]).is_none());
    }
}
