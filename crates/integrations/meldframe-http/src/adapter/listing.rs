//! How a tool is listed to a client: its name, description, schema and annotations.

use rmcp::model::{Tool, ToolAnnotations};
use serde_json::{Map, Value};

/// The listing of a tool: `schema` is the JSON Schema of its arguments (anything but an object is an empty schema). No
/// tool of the server is destructive but `delete_file` (see [`delete_tool_listing`]); `read_only` and `idempotent` are
/// what a call of it does.
fn listing(
    name: &'static str,
    description: &'static str,
    schema: Value,
    (read_only, destructive, idempotent): (bool, bool, bool),
) -> Tool {
    let schema = match schema {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    Tool::new(name, description, schema).annotate(
        ToolAnnotations::new()
            .read_only(read_only)
            .destructive(destructive)
            .idempotent(idempotent),
    )
}

/// The listing of a tool that only reads, so a call can be repeated.
pub(crate) fn read_tool_listing(
    name: &'static str,
    description: &'static str,
    schema: Value,
) -> Tool {
    listing(name, description, schema, (true, false, true))
}

/// The listing of a tool that writes to a file: every call carries an idempotency key, so the same call sent again
/// changes nothing more.
pub(crate) fn change_tool_listing(
    name: &'static str,
    description: &'static str,
    schema: Value,
) -> Tool {
    listing(name, description, schema, (false, false, true))
}

/// The listing of a tool that deletes what a person made (`delete_file`): destructive, and not idempotent (a second call
/// finds nothing).
#[cfg(feature = "files")]
pub(crate) fn delete_tool_listing(
    name: &'static str,
    description: &'static str,
    schema: Value,
) -> Tool {
    listing(name, description, schema, (false, true, false))
}

/// The listing of a tool that writes something new at each call.
#[cfg(feature = "review")]
pub(crate) fn add_tool_listing(
    name: &'static str,
    description: &'static str,
    schema: Value,
) -> Tool {
    listing(name, description, schema, (false, false, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hints(t: &Tool) -> (Option<bool>, Option<bool>, Option<bool>) {
        let a = t.annotations.as_ref().expect("annotations");
        (a.read_only_hint, a.destructive_hint, a.idempotent_hint)
    }

    #[test]
    fn a_listing_has_the_name_the_description_and_the_schema() {
        let t = read_tool_listing("t", "does t", json!({"type": "object"}));
        assert_eq!(t.name, "t");
        assert_eq!(t.description.as_deref(), Some("does t"));
        assert_eq!(t.input_schema.get("type"), Some(&json!("object")));
    }

    #[test]
    fn a_schema_that_is_not_an_object_is_an_empty_one() {
        let t = change_tool_listing("t", "d", json!([1]));
        assert!(t.input_schema.is_empty());
    }

    #[test]
    fn a_read_is_read_only_and_a_change_is_idempotent() {
        let read = read_tool_listing("t", "d", json!({}));
        assert_eq!(hints(&read), (Some(true), Some(false), Some(true)));
        let change = change_tool_listing("t", "d", json!({}));
        assert_eq!(hints(&change), (Some(false), Some(false), Some(true)));
    }

    #[cfg(feature = "review")]
    #[test]
    fn an_add_is_not_idempotent() {
        let add = add_tool_listing("t", "d", json!({}));
        assert_eq!(hints(&add), (Some(false), Some(false), Some(false)));
    }
}
