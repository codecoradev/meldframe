//! The seam of the checkpoint store: what a create answers and the `CheckpointStore` trait every adapter implements.

use super::CheckpointError;
use meldframe_activity::checkpoints::{Checkpoint, NewCheckpoint};

/// What [`CheckpointStore::create`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// The row, read back from the store: the one this call made, or the one an earlier identical call made.
    pub checkpoint: Checkpoint,
    /// Whether this call made the row (took a number); false for a retry of a key or of a run start.
    pub created: bool,
    /// The numbers of the rows this call rolled out of the file.
    pub rolled: Vec<u32>,
}

/// The seam. A call blocks, so the server runs it on the blocking pool.
pub trait CheckpointStore: std::fmt::Debug + Send + Sync {
    /// Make a row of `new` in a file, at the server's clock `at_ms`, or answer the row an earlier identical call made.
    /// `key` is the request's idempotency key (a person's call has one; a run start has none).
    fn create(
        &self,
        workspace: &str,
        file: &str,
        key: Option<&str>,
        new: &NewCheckpoint,
        at_ms: u64,
    ) -> Result<Made, CheckpointError>;

    /// The rows of a file, newest `n` first. A file with none, and another workspace's, is empty.
    fn list(&self, workspace: &str, file: &str) -> Result<Vec<Checkpoint>, CheckpointError>;
}
