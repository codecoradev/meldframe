//! The store of batch headers (E5.1, ADR-0021): the numbered batches of a file, each with its note and review state,
//! kept beside the op log and never in it.
//!
//! - A header is named by workspace, file, actor and key prefix (the batch of ADR-0016). [`BatchStore::record`] makes
//!   it on the first call that wrote ops of the prefix and updates it on later ones (a retry, the next part of an
//!   import): the number `n` is per file, from 1, never reused and given in the order headers are made.
//! - `rev` is one counter per file that orders every change of a header. A record that changes nothing and a review
//!   set to the state it has take no `rev`.
//! - `commands` and `written` only rise (and `written` never passes `commands`: a part of an import that brings it
//!   past raises `commands` to it), `last_seq` only rises, `first_seq`, `at_ms`, `tool` and `atomic` stay as
//!   the first call set them, the first note wins and a review survives a later record.
//! - The caps are the store's, so every adapter enforces them the same way, also when calls run at once: [`Caps`]
//!   (per actor in a file, per file, per workspace). A cap refuses a new header and never an update of one.
//! - A store never reaches another workspace's or another file's headers.
//!
//! [`BatchStore`] is the seam; [`MemoryBatches`] keeps the headers in memory, `PgStore` in Postgres
//! (`meldframe-store-pg`). With the cargo feature `contract`, [`contract`] is the set of cases every adapter passes.

mod caps;
#[cfg(feature = "contract")]
pub mod contract;
mod error;
mod rules;
mod seam;
mod store;

pub use caps::Caps;
pub use error::{ActivityError, CODES};
pub use rules::{
    MAX_DB_INT, cap_reached, check_actor, check_batch, check_query, merge, new_header,
};
pub use seam::{BatchStore, NoteOutcome, Page, Query, Recorded, Reviewed};
pub use store::MemoryBatches;
