//! Revert of a batch (E5.2) and checkpoints (E5.3), as pure functions over a tree and a slice of the log.

mod batch;
mod checkpoint;
mod record;
mod restore;

pub use batch::{
    Batch, LoggedOp, Revert, RevertError, SkipReason, Skipped, batch_index, revert_batch,
};
pub use checkpoint::{RUN_GAP_MS, RunDetector, starts_run};
pub use record::{ConfirmedLog, FOLD_CHUNK, MAX_LOG};
pub use restore::{RestoreError, restore_commands, state_at, state_at_doc};
