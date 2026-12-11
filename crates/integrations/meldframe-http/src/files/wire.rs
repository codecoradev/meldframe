//! A file as the wire shows it: an item of the list and the answer of a create or a rename.

use files_store::FileEntry;
use serde_json::{Value, json};

/// `{"id", "title", "seq", "createdAt", "updatedAt"}`: the title is `null` when there is none, the times are milliseconds
/// since the Unix epoch. Never content, a node or an op.
pub fn entry(e: &FileEntry) -> Value {
    json!({"id": e.id, "title": e.title, "seq": e.seq, "createdAt": e.created_ms, "updatedAt": e.updated_ms})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_has_the_documented_fields_and_a_null_title() {
        let e = FileEntry {
            id: "f".into(),
            title: None,
            seq: 3,
            created_ms: 10,
            updated_ms: 20,
        };
        assert_eq!(
            entry(&e),
            json!({"id": "f", "title": null, "seq": 3, "createdAt": 10, "updatedAt": 20})
        );
    }
}
