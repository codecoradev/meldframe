//! The host seam of a server: room, store, admission gate, the room registry, approvals, the batch check and the call log.
//!
//! This crate is portable: no IO, no async runtime, no network. Adapters for Postgres and the
//! transports live in later changes (E1.2, E1.3, E1.5).
//!
//! The admission gate ([`Gate`]) is the one way to get a [`Permit`]; every transport submits through it
//! (ADR-0010).
//!
//! # A write needs a permit
//!
//! `Room::accept(admission)` is the only way to write, and only the gate makes an [`Admission`], an op sealed
//! together with its permit: `Gate::submit(&who, ops)` returns them, `Room::accept` takes one (`tests/room.rs`
//! runs the whole path).
//!
//! That a write without a permit, a permit built by hand, or an op paired with a permit by hand does not
//! compile is pinned by the `trybuild` cases of this crate (`tests/ui`).
//!
//! The capabilities that sit on the gate are modules of this crate and are used by their path: [`rooms`] (the room
//! registry and the activity log), [`approvals`] (the approval path for a call with policy Ask), [`batch`] (the
//! all-or-nothing check of a batch of ops) and [`calls`] (the call log).

pub mod approvals;
pub mod batch;
pub mod calls;
mod client;
mod client_version;
mod gate;
mod op;
mod refusal;
mod room;
pub mod rooms;
mod store;

pub use client::AcceptedKinds;
pub use client_version::{ClientVersion, MinVersions, VersionRefusal};
pub use gate::{Admission, Gate, NodeFacts, Permit, Report};
pub use meldframe_principal::{ClientKind, Principal};
pub use op::Op;
pub use refusal::Refusal;
pub use room::{Accepted, REPLAY_PAGE, Room, RoomError, SnapshotWarning, touches};
pub use store::{
    Appended, MemoryStore, NewOp, OnRemove, RoomMeta, Snapshot, Store, StoreError, StoredOp,
};
