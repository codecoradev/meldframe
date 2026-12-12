//! The activity log seam: who did what, when, at which risk tier, for every accepted op.
//!
//! The log is for people and for live events (E1.4); it is not the source of truth. The store's op log is.
//! An entry is written after its op is in the store, so a failed write here is reported and never fails
//! the op (see [`accept_logged`](crate::accept_logged)). The log is best effort: after a failed write or a
//! crash between the store append and the log write an accepted op has no entry, and a retry of the same
//! key cannot repair that (it records nothing). A gap in `seq` shows the loss, and the store's `ops_after`
//! is the source to repair from. The trait is synchronous and holds no connection type; a database
//! adapter comes later.

use meldframe_module::RiskTier;
use meldframe_protocol::Command;
use std::collections::{HashMap, VecDeque};
use std::fmt;

/// What a command did, with a stable name that reads back from a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityKind {
    AddNode,
    UpdateNode,
    RemoveNode,
    Reparent,
    Reorder,
    /// Any variable command (`add_variable`, `set_variable_value`, a collection or a mode).
    Variable,
}

impl ActivityKind {
    /// Every kind, in a fixed order.
    pub const ALL: [ActivityKind; 6] = [
        ActivityKind::AddNode,
        ActivityKind::UpdateNode,
        ActivityKind::RemoveNode,
        ActivityKind::Reparent,
        ActivityKind::Reorder,
        ActivityKind::Variable,
    ];

    /// The stable name (`add_node`, `update_node`, `remove_node`, `reparent`, `reorder`, `variable`).
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityKind::AddNode => "add_node",
            ActivityKind::UpdateNode => "update_node",
            ActivityKind::RemoveNode => "remove_node",
            ActivityKind::Reparent => "reparent",
            ActivityKind::Reorder => "reorder",
            ActivityKind::Variable => "variable",
        }
    }

    /// The kind with this name; `None` for a name this version does not know (written by a newer one).
    pub fn parse(name: &str) -> Option<ActivityKind> {
        ActivityKind::ALL.into_iter().find(|k| k.as_str() == name)
    }
}

/// One accepted op.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityEntry {
    /// The op's sequence number in its room.
    pub seq: u64,
    /// Who: the principal's actor.
    pub actor: String,
    /// What: the command kind.
    pub kind: ActivityKind,
    /// What: the node the command is about (for a reparent or a reorder, the node that moves).
    pub node_id: String,
    /// When: the clock value the caller gave to `accept_logged`. The crate reads no wall clock, so the unit
    /// (for example milliseconds since the epoch) is the caller's.
    pub at: u64,
    /// The risk tier the gate decided the op at.
    pub tier: RiskTier,
}

impl ActivityEntry {
    /// The kind and the node id of a command.
    pub fn describe(cmd: &Command) -> (ActivityKind, String) {
        match cmd {
            Command::UpdateNode { id, .. } => (ActivityKind::UpdateNode, id.clone()),
            Command::AddNode { node, .. } => (ActivityKind::AddNode, node.id.clone()),
            Command::RemoveNode { id } => (ActivityKind::RemoveNode, id.clone()),
            Command::Reparent { id, .. } => (ActivityKind::Reparent, id.clone()),
            Command::Reorder { id, .. } => (ActivityKind::Reorder, id.clone()),
            // The first id a variable command touches (without the `$var:` or `$col:` prefix).
            other => (
                ActivityKind::Variable,
                meldframe_variables::touched(other)
                    .first()
                    .and_then(|t| t.split_once(':').map(|(_, id)| id.to_string()))
                    .unwrap_or_default(),
            ),
        }
    }
}

/// Why an activity log call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivityError {
    /// The adapter could not reach its backend (a database adapter uses this).
    Unavailable(String),
    /// An entry whose sequence number is not above the last one kept for the room.
    OutOfOrder { seq: u64, last: u64 },
}

impl fmt::Display for ActivityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ActivityError::Unavailable(why) => write!(f, "activity log unavailable: {why}"),
            ActivityError::OutOfOrder { seq, last } => {
                write!(f, "entry {seq} is not above the last entry {last}")
            }
        }
    }
}

impl std::error::Error for ActivityError {}

/// The seam. Every method takes the room id, so one log serves every room. Entries are recorded in sequence
/// order, one call at a time.
pub trait ActivityLog {
    /// Keep an entry for the room.
    fn record(&mut self, room: &str, entry: ActivityEntry) -> Result<(), ActivityError>;

    /// At most `limit` entries with a sequence number above `seq`, in order (the same paging rule as
    /// `Store::ops_after`).
    fn entries_after(
        &self,
        room: &str,
        seq: u64,
        limit: usize,
    ) -> Result<Vec<ActivityEntry>, ActivityError>;

    /// Drop what the log holds in memory for a room that has been closed. The registry calls it when it
    /// closes a room (`close` and `close_idle`); a reopened room starts its log again, and its ops stay in the
    /// store. The default does nothing, for an adapter that keeps its entries somewhere else.
    fn forget(&mut self, _room: &str) {}
}

/// A log that keeps the newest entries of each room in memory. For tests and for a room that does not need
/// its activity to survive a restart. It is bounded: a room keeps at most
/// [`DEFAULT_ROOM_CAP`](Self::DEFAULT_ROOM_CAP) entries (the oldest go first), and the registry makes it
/// forget a room when the room closes, so the memory it holds does not grow with the ops a server has
/// ever accepted. The store's op log stays the source of truth and is not capped here.
#[derive(Debug)]
pub struct MemoryActivityLog {
    rooms: HashMap<String, Kept>,
    room_cap: usize,
}

/// One room's entries and the last sequence number written, which the order rule reads even after the
/// entry itself has been dropped to make room.
#[derive(Debug, Default)]
struct Kept {
    entries: VecDeque<ActivityEntry>,
    last: Option<u64>,
}

impl Default for MemoryActivityLog {
    fn default() -> Self {
        Self::with_room_cap(Self::DEFAULT_ROOM_CAP)
    }
}

impl MemoryActivityLog {
    /// The entries a room keeps unless a cap is given.
    pub const DEFAULT_ROOM_CAP: usize = 1_000;

    pub fn new() -> Self {
        Self::default()
    }

    /// A log that keeps at most `cap` entries for each room (at least 1).
    pub fn with_room_cap(cap: usize) -> Self {
        MemoryActivityLog {
            rooms: HashMap::new(),
            room_cap: cap.max(1),
        }
    }
}

impl ActivityLog for MemoryActivityLog {
    fn record(&mut self, room: &str, entry: ActivityEntry) -> Result<(), ActivityError> {
        let kept = self.rooms.entry(room.to_string()).or_default();
        if let Some(last) = kept.last
            && entry.seq <= last
        {
            return Err(ActivityError::OutOfOrder {
                seq: entry.seq,
                last,
            });
        }
        kept.last = Some(entry.seq);
        if kept.entries.len() >= self.room_cap {
            kept.entries.pop_front();
        }
        kept.entries.push_back(entry);
        Ok(())
    }

    fn forget(&mut self, room: &str) {
        self.rooms.remove(room);
    }

    fn entries_after(
        &self,
        room: &str,
        seq: u64,
        limit: usize,
    ) -> Result<Vec<ActivityEntry>, ActivityError> {
        Ok(self
            .rooms
            .get(room)
            .map(|k| {
                k.entries
                    .iter()
                    .filter(|e| e.seq > seq)
                    .take(limit)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }
}
