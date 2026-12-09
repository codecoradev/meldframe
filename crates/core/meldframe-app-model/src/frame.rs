//! The messages of the live connection, as the transport decodes them.

use crate::activity::BatchHeader;
use crate::checkpoint::CheckpointRow;
use meldframe_activity::{Feed, Fetch};
use meldframe_protocol::Command;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A message of the live connection, as the transport decodes it.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[allow(
    clippy::large_enum_variant,
    reason = "short-lived values; boxing would leak into every consumer pattern"
)]
pub enum Frame {
    /// Nothing to say; the connection is alive.
    Heartbeat {},
    /// The server dropped frames after `after_seq` for this client (it was too slow): subscribe again from
    /// there. `latest_seq` is the newest number the server has.
    Resync {
        #[ts(type = "number")]
        after_seq: u64,
        #[ts(type = "number")]
        latest_seq: u64,
    },
    /// An accepted op, numbered, with the actor the server stamped on it. The person's own ops come back
    /// this way, which confirms them. `key` is the idempotency key of the op: the app recognises its own op
    /// by it. A shell that does not carry it (an old server) leaves it out, and the app compares the actor
    /// and the command instead.
    Event {
        #[ts(type = "number")]
        seq: u64,
        actor: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        command: Command,
    },
    /// The server answered the send of the op with this key: it was applied as event `seq` (for a repeated
    /// key, the first time, and nothing was written). When the app already follows the file up to `seq`
    /// (a reload went past it) the op is done; otherwise its event is still to come and this changes
    /// nothing. Contract of the shell: after a reload it sends the unconfirmed ops again and must report
    /// every answer this way, including the one for a repeated key; until it does, an op the snapshot already
    /// holds stays pending and counts against the cap. The shell side is not built yet: only the test harness
    /// of the `app_*` tests of `meldframe-server` emits this frame.
    Acked {
        key: String,
        #[ts(type = "number")]
        seq: u64,
    },
    /// The server turned this client away for good (E8.1.8): `client_kind_refused` or `client_too_old`. It comes from the
    /// answer to an op, the load of the file or the handshake of the socket (`Wire::OpRefused`, `Wire::ConnectRefused`); the
    /// message is the server's, already made safe to show and capped. The app halts the connection and says why in
    /// `AppState::client_refusal`.
    ClientRefused { code: String, message: String },
    /// The server refused the op with this idempotency key. No wording: the front end writes the text.
    Rejected {
        key: String,
        code: String,
        retryable: bool,
    },
    /// The header of a numbered batch was written or changed (`ServerMsg::Batch`, ephemeral: a hint over the log, so a
    /// lost one is healed by a fetch). `unreviewed_count` is the server's count as of this change.
    Batch {
        header: BatchHeader,
        unreviewed_count: u32,
    },
    /// An actor changed these nodes (`ServerMsg::Touch`, ephemeral): the app draws its touch ring unless the actor is
    /// the person. `seq` is the newest op it is about.
    Touch {
        actor: String,
        ids: Vec<String>,
        #[ts(type = "number")]
        seq: u64,
    },
    /// The server refused the `subscribe` the app sent on the live socket after a marker or a gap (`ServerMsg::Error` with
    /// the id of that subscribe; an answer to an older one is the shell's to drop). `code` is the machine code as the
    /// server wrote it (`rate_limited`, `unavailable`, `bad_request`, ...); it is `None` when the frame has none or is not
    /// a readable one, and the app then gives the connection up. `retry_after_ms` is how long the server asks the client
    /// to wait. The app decides: send it again, wait for the marker, or go offline (`meldframe_app::link::subscribe`).
    SubscribeRefused {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        retry_after_ms: Option<u64>,
    },
    /// A checkpoint row was made (`ServerMsg::Checkpoint`, ephemeral: a hint, the list route is the truth). A row more
    /// than one `n` above the highest held makes the app fetch the list.
    Checkpoint { checkpoint: CheckpointRow },
}

impl Frame {
    /// Hand what this frame tells the feed over (a batch header or a touch hint): a plain mapping; the order the feed
    /// takes things in is its own (`Feed::header`). The fetch that heal rule (a) asks for, if any.
    pub fn observe(self, feed: &mut Feed, now_ms: u64) -> Option<Fetch> {
        match self {
            Frame::Batch {
                header,
                unreviewed_count,
            } => feed.header(now_ms, header, unreviewed_count),
            Frame::Touch { actor, ids, .. } => {
                feed.touch(now_ms, &actor, &ids);
                None
            }
            _ => None,
        }
    }
}
