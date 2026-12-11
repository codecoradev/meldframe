//! The stores of the activity group: the batch headers of the Activity panel and the checkpoints (E5.1 and E5.3).
//!
//! Each store is a module behind a cargo feature of its own, so a deployment that leaves a capability out does not
//! carry its store: [`activity`] (feature `activity`, ADR-0021: the numbered batches of a file with their note and
//! review state) and [`checkpoints`] (feature `checkpoints`, ADR-0023: the numbered rows of a file). Both are kept
//! beside the op log and never in it, with an in-memory adapter and, with the cargo feature `contract`, the cases
//! that every adapter passes (`PgStore` in `meldframe-store-pg` runs them).

#[cfg(feature = "activity")]
pub mod activity;
#[cfg(feature = "checkpoints")]
pub mod checkpoints;
#[cfg(any(feature = "activity", feature = "checkpoints"))]
mod keyed;
