//! The in-memory adapter of the store seam.

use super::{Appended, NewOp, Snapshot, Store, StoreError, StoredOp};
use std::collections::HashMap;

#[derive(Debug, Default)]
struct RoomLog {
    /// The number of the op before the first one this log holds: 0 for a name that was never deleted, and one above the
    /// old head of a name that was (ADR-0029), so a file made again never repeats a number of the file that went.
    base: u64,
    ops: Vec<StoredOp>,
    /// `(actor, key)` to sequence number.
    keys: HashMap<(String, String), u64>,
    snapshot: Option<Snapshot>,
    created_ms: u64,
    updated_ms: u64,
    /// The size of the ops as the gate counts it (the compact JSON of each command).
    bytes: u64,
    /// The title the file list shows (ADR-0029); the store keeps it and reads none of it.
    title: Option<String>,
}

/// What a room of a [`MemoryStore`] holds, for a list of files: the number of its last op, when it was made and last
/// written (the store's clock, see [`MemoryStore::with_clock`]), the size of its ops and the title it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomMeta {
    /// The number of the last op, which is the floor of a room that has none.
    pub seq: u64,
    /// How many ops the room holds.
    pub ops: u64,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub bytes: u64,
    pub title: Option<String>,
}

/// Told the key of a room that was removed with [`MemoryStore::remove_room`], so the in-memory stores that keep rows
/// beside the log (batch headers, checkpoints, critique lists) drop the file's rows with it, as the foreign keys of
/// the Postgres schema do.
pub type OnRemove = Box<dyn Fn(&str) + Send + Sync>;

/// A store that keeps everything in memory. For tests and for a room that does not need to survive a
/// restart.
#[derive(Default)]
pub struct MemoryStore {
    rooms: HashMap<String, RoomLog>,
    /// Per removed room that had ops: where the next room of that key starts counting (one above the old head). Grows by one
    /// entry for each name that is deleted with ops in it, and is lost with the process, like the rooms.
    floors: HashMap<String, u64>,
    clock: Option<fn() -> u64>,
    on_remove: Vec<OnRemove>,
}

impl std::fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryStore")
            .field("rooms", &self.rooms.len())
            .finish_non_exhaustive()
    }
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// A store that stamps each room with `clock` (milliseconds since the Unix epoch) when it is made and when an
    /// op is written to it. The crate reads no wall clock itself (it builds for `wasm32`), so a store made with
    /// [`MemoryStore::new`] stamps 0.
    pub fn with_clock(clock: fn() -> u64) -> Self {
        MemoryStore {
            clock: Some(clock),
            ..Self::default()
        }
    }

    fn now(&self) -> u64 {
        self.clock.map_or(0, |c| c())
    }

    fn room_at(&mut self, room: &str, at_ms: u64) -> &mut RoomLog {
        let base = self.floors.get(room).copied().unwrap_or(0);
        self.rooms
            .entry(room.to_string())
            .or_insert_with(|| RoomLog {
                base,
                created_ms: at_ms,
                updated_ms: at_ms,
                ..RoomLog::default()
            })
    }

    fn room_mut(&mut self, room: &str) -> &mut RoomLog {
        let now = self.now();
        self.room_at(room, now)
    }

    /// Make an empty room (a file with no ops) stamped `at_ms` when there is none. True when it was made.
    pub fn ensure_room(&mut self, room: &str, at_ms: u64) -> bool {
        let made = !self.rooms.contains_key(room);
        self.room_at(room, at_ms);
        made
    }

    /// Give a room the title the file list shows, or take it away with `None`. False when there is no such room.
    pub fn set_room_title(&mut self, room: &str, title: Option<String>) -> bool {
        self.rooms.get_mut(room).map(|l| l.title = title).is_some()
    }

    /// What the room holds; `None` when there is no such room.
    pub fn room_meta(&self, room: &str) -> Option<RoomMeta> {
        self.rooms.get(room).map(Self::meta_of)
    }

    fn meta_of(l: &RoomLog) -> RoomMeta {
        RoomMeta {
            seq: l.base + l.ops.len() as u64,
            ops: l.ops.len() as u64,
            created_ms: l.created_ms,
            updated_ms: l.updated_ms,
            bytes: l.bytes,
            title: l.title.clone(),
        }
    }

    /// Every room with what it holds, in no particular order.
    pub fn room_metas(&self) -> impl Iterator<Item = (&str, RoomMeta)> {
        self.rooms
            .iter()
            .map(|(k, l)| (k.as_str(), Self::meta_of(l)))
    }

    /// Remove a room, its log and its snapshot, and tell every [`OnRemove`] hook; what it held, or `None` when there
    /// was no such room. A room that had ops leaves its floor: a room made under the same key later numbers its ops
    /// above the old head (see [`Store::seq_floor`]).
    pub fn remove_room(&mut self, room: &str) -> Option<RoomMeta> {
        let gone = self.rooms.remove(room).map(|l| Self::meta_of(&l))?;
        if gone.seq > 0 {
            let floor = self.floors.entry(room.to_owned()).or_insert(0);
            *floor = (*floor).max(gone.seq + 1);
        }
        for hook in &self.on_remove {
            hook(room);
        }
        Some(gone)
    }

    /// Call `hook` with the key of every room removed from now on.
    pub fn on_remove(&mut self, hook: OnRemove) {
        self.on_remove.push(hook);
    }
}

impl Store for MemoryStore {
    fn append(&mut self, room: &str, op: NewOp) -> Result<Appended, StoreError> {
        let now = self.now();
        let log = self.room_mut(room);
        let id = (op.actor.clone(), op.key.clone());
        if let Some(&seq) = log.keys.get(&id) {
            let first = &log.ops[(seq - log.base) as usize - 1];
            if serde_json::to_value(&first.command).ok() != serde_json::to_value(&op.command).ok() {
                return Err(StoreError::KeyReused { seq });
            }
            return Ok(Appended {
                seq,
                written: false,
            });
        }
        let seq = log.base + log.ops.len() as u64 + 1;
        log.bytes += serde_json::to_vec(&op.command).map_or(0, |v| v.len() as u64);
        log.updated_ms = now;
        log.keys.insert(id, seq);
        log.ops.push(StoredOp {
            seq,
            actor: op.actor,
            key: op.key,
            command: op.command,
        });
        Ok(Appended { seq, written: true })
    }

    fn find(&self, room: &str, actor: &str, key: &str) -> Result<Option<u64>, StoreError> {
        let id = (actor.to_string(), key.to_string());
        Ok(self.rooms.get(room).and_then(|l| l.keys.get(&id).copied()))
    }

    fn latest_seq(&self, room: &str) -> Result<u64, StoreError> {
        // A name with no room that held ops before is at its floor: the next op is the one above it.
        Ok(match self.rooms.get(room) {
            Some(l) => l.base + l.ops.len() as u64,
            None => self.floors.get(room).copied().unwrap_or(0),
        })
    }

    fn seq_floor(&self, room: &str) -> Result<u64, StoreError> {
        Ok(match self.rooms.get(room) {
            Some(l) => l.base,
            None => self.floors.get(room).copied().unwrap_or(0),
        })
    }

    fn ops_after(&self, room: &str, seq: u64, limit: usize) -> Result<Vec<StoredOp>, StoreError> {
        Ok(self
            .rooms
            .get(room)
            .map(|l| {
                let skip = usize::try_from(seq.saturating_sub(l.base)).unwrap_or(usize::MAX);
                l.ops.iter().skip(skip).take(limit).cloned().collect()
            })
            .unwrap_or_default())
    }

    fn save_snapshot(&mut self, room: &str, snapshot: Snapshot) -> Result<(), StoreError> {
        let Some(log) = self.rooms.get_mut(room) else {
            return Err(StoreError::SnapshotAhead {
                seq: snapshot.seq,
                log: 0,
            });
        };
        let head = log.base + log.ops.len() as u64;
        if snapshot.seq > head {
            return Err(StoreError::SnapshotAhead {
                seq: snapshot.seq,
                log: head,
            });
        }
        if let Some(prev) = &log.snapshot
            && snapshot.seq <= prev.seq
        {
            return Err(StoreError::SnapshotStale {
                seq: snapshot.seq,
                latest: prev.seq,
            });
        }
        log.snapshot = Some(snapshot);
        Ok(())
    }

    fn latest_snapshot(&self, room: &str) -> Result<Option<Snapshot>, StoreError> {
        Ok(self.rooms.get(room).and_then(|l| l.snapshot.clone()))
    }
}
