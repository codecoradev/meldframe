//! What the gate may know about the file's tree when it decides the tier of an op.

/// What the gate may know about the file's tree, read at submit time, so that the tier of an op can depend on
/// it (ADR-0010) without the gate holding the file state. The room registry gives the implementation.
pub trait NodeFacts {
    /// True when removing `node_id` is a small delete: the node is in the file, is not a frame, and its
    /// subtree is within the limit. False for anything else, including a node the facts do not know.
    fn delete_is_small(&self, node_id: &str) -> bool;
}

/// No facts: no delete is small.
impl NodeFacts for () {
    fn delete_is_small(&self, _: &str) -> bool {
        false
    }
}
