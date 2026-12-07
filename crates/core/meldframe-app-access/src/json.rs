//! Reading a body of the server field by field. Every body is read as a `serde_json::Value`, which the app layer links
//! for its other answers, and each field is taken by hand: a derived `Deserialize` of a struct with an optional or an
//! untagged part adds a deserializer of its own to the page for each answer (about 30 KiB of code for the three bodies of
//! this crate), and the web build is held to a size budget (E8.4.4).
//!
//! The rule is the one a derive with `#[serde(default)]` would give: a field that is absent, or `null` where it is
//! optional, is left out; a field of the wrong type makes the whole body not the server's; a field no one here knows is
//! ignored.

use serde_json::{Map, Value};

/// The members of an object body.
pub(crate) type Object = Map<String, Value>;

/// The value of a body, or `None` for a text that is not JSON (or is nested too deep to read).
pub(crate) fn parse(body: &str) -> Option<Value> {
    serde_json::from_str(body).ok()
}

/// The items of a list body: the bare list, or the list under `key` of an object.
pub(crate) fn list<'a>(body: &'a Value, key: &str) -> Option<&'a [Value]> {
    match body {
        Value::Array(items) => Some(items),
        Value::Object(members) => field(members, key)?.as_array().map(Vec::as_slice),
        _ => None,
    }
}

/// The member `key` of an object. Kept out of line on purpose: the search of the map is inlined at every call otherwise, and
/// a body is read with about twenty of them.
#[inline(never)]
pub(crate) fn field<'a>(o: &'a Object, key: &str) -> Option<&'a Value> {
    o.get(key)
}

/// A required text.
pub(crate) fn text<'a>(o: &'a Object, key: &str) -> Option<&'a str> {
    field(o, key)?.as_str()
}

/// A required whole number.
pub(crate) fn number(o: &Object, key: &str) -> Option<u64> {
    field(o, key)?.as_u64()
}

/// An optional text: `Ok(None)` when absent or `null`, `Err` when it is something else.
pub(crate) fn opt_text<'a>(o: &'a Object, key: &str) -> Result<Option<&'a str>, ()> {
    match field(o, key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(()),
    }
}

/// The value a word stands for in `table`, if it is in it.
pub(crate) fn by_word<T: Copy>(table: &[(&str, T)], word: Option<&str>) -> Option<T> {
    table
        .iter()
        .find(|(w, _)| Some(*w) == word)
        .map(|(_, v)| *v)
}

/// An optional whole number: `Ok(None)` when absent or `null`, `Err` when it is something else.
pub(crate) fn opt_number(o: &Object, key: &str) -> Result<Option<u64>, ()> {
    match field(o, key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or(()),
    }
}
