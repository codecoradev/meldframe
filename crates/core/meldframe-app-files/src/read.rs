//! Reading the bodies of the file routes field by field (as `meldframe-app-access` reads its own: a derived `Deserialize` adds code to
//! the page, and the web build is held to a size budget). A field that is absent or `null` where it is optional is left out; a field
//! of the wrong type, an id that is not a file id or a time the server cannot have written makes the whole body not the server's. Every
//! text that is kept is made safe and capped here (rule U9).

use crate::step::MAX_TITLE_CHARS;
use meldframe_app_model::{FileRow, MAX_SAFE_INT};
use meldframe_text::{file_name, label, plain};
use serde_json::{Map, Value};

/// The most files one page may hold (the route's own limit is 100).
const MAX_PAGE_ITEMS: usize = 200;
/// The longest cursor kept: the server's is a time and a file id.
const MAX_CURSOR: usize = 192;

/// One page of the list: the rows and where the next page starts.
pub(crate) struct Page {
    pub(crate) rows: Vec<FileRow>,
    pub(crate) next: Option<String>,
}

fn object(body: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(body).ok()? {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

fn time(o: &Map<String, Value>, key: &str) -> Option<u64> {
    o.get(key)?.as_u64().filter(|n| *n <= MAX_SAFE_INT)
}

/// A file of the list or the one a create or a rename answers with. `current` is the id of the open file.
fn entry(v: &Value, current: Option<&str>) -> Option<FileRow> {
    let o = v.as_object()?;
    let id = o.get("id")?.as_str()?;
    file_name(id).ok()?;
    if id.contains(['/', '\\']) {
        return None;
    }
    let title = match o.get("title") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(label(t, MAX_TITLE_CHARS)).filter(|t| !t.is_empty()),
        Some(_) => return None,
    };
    Some(FileRow {
        id: id.to_owned(),
        title,
        seq: time(o, "seq")?,
        created_at_ms: time(o, "createdAt")?,
        updated_at_ms: time(o, "updatedAt")?,
        current: current == Some(id),
        busy: false,
    })
}

/// The body of `GET /v1/files`: `{"files": [...], "next"?: text}`.
pub(crate) fn page(body: &str, current: Option<&str>) -> Option<Page> {
    let o = object(body)?;
    let items = o.get("files")?.as_array()?;
    if items.len() > MAX_PAGE_ITEMS {
        return None;
    }
    let rows = items
        .iter()
        .map(|v| entry(v, current))
        .collect::<Option<Vec<_>>>()?;
    let next = match o.get("next") {
        None | Some(Value::Null) => None,
        Some(Value::String(c)) if plain(c, MAX_CURSOR, MAX_CURSOR).is_ok() => Some(c.clone()),
        Some(_) => return None,
    };
    Some(Page { rows, next })
}

/// The body of a create or a rename: `{"file": {...}}`.
pub(crate) fn one(body: &str, current: Option<&str>) -> Option<FileRow> {
    entry(object(body)?.get("file")?, current)
}
