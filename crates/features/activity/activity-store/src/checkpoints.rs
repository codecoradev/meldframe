//! The store of checkpoints (E5.3, ADR-0023): the numbered rows of a file, kept beside the op log and never in it.
//!
//! - A row is named by workspace and file. `n` is per file, from 1, never reused (a roll deletes rows and the counter
//!   goes on) and given in the order rows are made; a list is newest `n` first and needs no paging, because the shares
//!   of [`meldframe_activity::checkpoints`] bound a file to 100 rows.
//! - The rules are `meldframe_activity::checkpoints::roll` and [`plan`]: a `manual` row is refused at its share or its actor's cap
//!   (`checkpoint_full`) and never rolled out, the automatic kinds roll inside their own share and are never refused.
//!   The rule is one pure function over the rows of the file, so every adapter plans the same way and differs only in
//!   where it keeps the rows and how it holds the lock.
//! - A request with a key is unique per (file, actor, key): the same request again returns its row and writes nothing,
//!   a different one is `key_reused` with the first row's number. A run start is unique per (file, actor, `seq`).
//! - A store never reaches another workspace's or another file's rows.
//!
//! [`CheckpointStore`] is the seam; [`MemoryCheckpoints`] keeps the rows in memory, `PgStore` in Postgres
//! (`meldframe-store-pg`). With the cargo feature `contract`, [`contract`] is the set of cases every adapter passes.

#[cfg(feature = "contract")]
pub mod contract;
mod error;
mod rules;
mod seam;
mod store;

pub use error::{CODES, CheckpointError};
pub use rules::{Held, MAX_KEY, Plan, check_key, plan};
pub use seam::{CheckpointStore, Made};
pub use store::MemoryCheckpoints;
