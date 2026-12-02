//! The keys of the panel's elements, made from what a part is (the id of a collection, of a variable, with the id of a mode) and never
//! from where it stands, so that a row that moves while a field of it has the focus (a variable added above it, the search narrowing
//! the list) keeps its identity and the focus stays on it.
//!
//! A key is `kind@identity`. An id is of the characters `A-Z a-z 0-9 _ : . -` (`meldframe_protocol::valid_id`), so it holds no `@` and
//! no two parts share a key. The functions are `pub` (and hidden from the docs) as test support, so that the tests ask the tree for a
//! key by the same rule the panel uses; a host does not need them.

/// The identity of a target of the manage view: `collection@c1`, `mode@c1@dark`, `variable@bg`.
pub fn target(t: &meldframe_app_model::ManageTarget) -> String {
    use meldframe_app_model::ManageTarget as T;
    match t {
        T::Collection { id } => format!("collection@{id}"),
        T::Mode { collection, id } => format!("mode@{collection}@{id}"),
        T::Variable { id } => format!("variable@{id}"),
    }
}

/// The key of the search field in the view state and the tree.
pub const SEARCH: &str = "search";

/// The key of the field of a form in the view state: `form-collection`, `form-mode`, `form-variable`.
pub fn draft_key(id: &str) -> String {
    format!("form-{id}")
}

/// The key of a part of a collection: `modes@c1`.
pub fn collection(kind: &str, id: &str) -> String {
    format!("{kind}@{id}")
}

/// The key of a part of a variable: `var-name@v3`.
pub fn variable(kind: &str, id: &str) -> String {
    format!("{kind}@{id}")
}

/// The key of the value field of a variable in a mode: `var-value@v3@dark`. A mode switch shows another value in the same row, which is
/// another field.
pub fn value(variable: &str, mode: &str) -> String {
    format!("var-value@{variable}@{mode}")
}

/// The key of a heading of a type in a collection: `type@c1@color`.
pub fn heading(collection: &str, kind: &str) -> String {
    format!("type@{collection}@{kind}")
}

/// The key of a part of a mode: `manage-mode@c1@dark`.
pub fn mode(kind: &str, collection: &str, mode: &str) -> String {
    format!("{kind}@{collection}@{mode}")
}
