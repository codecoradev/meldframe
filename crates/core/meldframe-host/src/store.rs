//! The store seam: where a room keeps its log and snapshots.
//!
//! The log is append-only. Each op is kept with its actor, its idempotency key and a sequence number
//! (1, 2, 3 ... per room, no gaps). `meldframe-host` ships an in-memory adapter; Postgres comes in a
//! later change (E1.2). The trait is synchronous and holds no connection type, so the room stays
//! portable.

mod error;
mod memory;
mod seam;
mod types;

pub use error::StoreError;
pub use memory::{MemoryStore, OnRemove, RoomMeta};
pub use seam::Store;
pub use types::{Appended, NewOp, Snapshot, StoredOp};
