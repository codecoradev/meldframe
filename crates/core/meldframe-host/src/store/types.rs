//! The values a store takes and gives: an op to append, an op in the log, the result of an append and a snapshot.

use meldframe_protocol::{Command, Node, Variables};

/// An op to append.
#[derive(Debug, Clone)]
pub struct NewOp {
    pub actor: String,
    /// Idempotency key, unique per actor within a room.
    pub key: String,
    pub command: Command,
}

/// An op in the log.
#[derive(Debug, Clone)]
pub struct StoredOp {
    pub seq: u64,
    pub actor: String,
    pub key: String,
    pub command: Command,
}

/// The result of an append.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Appended {
    pub seq: u64,
    /// False when the key was already in the log: `seq` is the first write's and nothing was written.
    pub written: bool,
}

/// The tree and the variables of a room as they were after op `seq`.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub seq: u64,
    pub nodes: Vec<Node>,
    /// The collections and variables at `seq`; empty for a file without any.
    pub variables: Variables,
}
