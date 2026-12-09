//! The changes after a number (`GET /v1/files/{file}/changes?after=N`): the ops the live stream would replay, for a client that
//! cannot keep a WebSocket open and asks for them in turn (the polling fallback of the browser client, E8.4.2).
//!
//! An answer is a page of the log in order, each op as the live socket's `event` frame carries it, the head of the file at the
//! time of the read, and whether more follow. The client's number is the number of the last op it applied: it asks again from
//! there, never from 0, and an op it has already applied is harmless (its number is not new).

use crate::command::Command;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One accepted op, numbered: the `event` frame of the live socket without its room.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Change {
    #[ts(type = "number")]
    pub seq: u64,
    pub actor: String,
    /// The idempotency key the op was sent under: a client recognises its own op by it.
    pub key: String,
    pub command: Command,
}

/// The marker a client that asks from a number the file has not reached gets: the same as the live socket's `resync` frame, so
/// the client reads one meaning from both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangesResync {
    #[ts(type = "number")]
    pub after_seq: u64,
    #[ts(type = "number")]
    pub latest_seq: u64,
}

/// A page of the changes after a number.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangesPage {
    /// The newest number of the file when it was read (0 for a file with no ops).
    #[ts(type = "number")]
    pub seq: u64,
    /// The ops after the asked number, oldest first, at most one page of them.
    pub events: Vec<Change>,
    /// More ops follow the last of `events`: ask again from its number at once.
    #[serde(default)]
    pub more: bool,
    /// The asked number is ahead of the file: the client must start again from `after_seq`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resync: Option<ChangesResync>,
}
