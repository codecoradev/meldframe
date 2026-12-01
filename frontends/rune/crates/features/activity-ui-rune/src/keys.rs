//! The keys of the panel's elements, made from what a part is (the actor of a lane, the actor and key prefix of a batch, the id of a
//! checkpoint) and never from where it stands, so that a lane or a row that moves while a question is open keeps its identity and the
//! focus goes back to the control that opened the question.
//!
//! A key is `kind@identity`: the kind never holds an `@`, so the first one splits it and no two parts can share a key. The identity of
//! a batch is the length of the actor, then the actor, then the prefix, so that an actor that holds a dot cannot be mistaken for
//! another actor with another prefix. Two rows with one identity (a lane that lists a prefix twice) get one key; Rune renames the
//! later one `key#dup1` and warns, and `tests/keys.rs` holds that they stay two elements.
//!
//! The panel uses these functions itself; they are `pub` (and hidden from the docs) as test support, so that the integration tests ask
//! the tree for a key by the same rule and a test cannot drift from the panel. A host does not need them.

/// The key of a part of a lane: `lane-head@agent:claude`.
pub fn lane(kind: &str, actor: &str) -> String {
    format!("{kind}@{actor}")
}

/// The key of a part of a batch: `revert@12.agent:claude.b3`.
pub fn batch(kind: &str, actor: &str, prefix: &str) -> String {
    format!("{kind}@{}.{actor}.{prefix}", actor.len())
}

/// The key of a part of a checkpoint: `restore@cp2`.
pub fn checkpoint(kind: &str, id: &str) -> String {
    format!("{kind}@{id}")
}
