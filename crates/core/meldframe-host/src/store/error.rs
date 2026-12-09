//! Why a store call failed.

use std::fmt;

/// Why a store call failed. These are failures of the store, not refusals of an op.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// A snapshot names a sequence number the log has not reached.
    SnapshotAhead { seq: u64, log: u64 },
    /// A snapshot is older than the latest one saved.
    SnapshotStale { seq: u64, latest: u64 },
    /// The key is already in the log for this actor, but with a different command: a client bug or a key
    /// collision. Nothing was written; `seq` is the first write's.
    KeyReused { seq: u64 },
    /// The adapter could not reach its backend (a database adapter uses this).
    Unavailable(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::SnapshotAhead { seq, log } => {
                write!(f, "snapshot at {seq} is ahead of the log at {log}")
            }
            StoreError::SnapshotStale { seq, latest } => {
                write!(f, "snapshot at {seq} is older than the latest at {latest}")
            }
            StoreError::KeyReused { seq } => {
                write!(f, "the key was used at {seq} for a different command")
            }
            StoreError::Unavailable(why) => write!(f, "store unavailable: {why}"),
        }
    }
}

impl std::error::Error for StoreError {}
