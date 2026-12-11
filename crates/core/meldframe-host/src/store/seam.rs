//! The `Store` trait, the seam every adapter implements.

use super::{Appended, NewOp, Snapshot, StoreError, StoredOp};

/// The seam. Every method takes the room id, so one store serves every room.
///
/// Contract for every adapter: an append is atomic per room (check the key, take the next number, write: no
/// gap, no duplicate `(room, actor, key)`). The room actor owns its store and calls it one call at a time,
/// which is why the methods take `&mut self`; an adapter over a shared backend keeps its own connection and
/// enforces the same rule there (for a database: a unique `(room, actor, key)` and a per-room counter).
pub trait Store {
    /// Append an op. A key that is already in the log for this actor in this room with the same command
    /// returns the first write's sequence number with `written: false` and writes nothing; with a different
    /// command it is refused as `KeyReused`.
    fn append(&mut self, room: &str, op: NewOp) -> Result<Appended, StoreError>;

    /// The sequence number of an actor's op by key, if it is in the log.
    fn find(&self, room: &str, actor: &str, key: &str) -> Result<Option<u64>, StoreError>;

    /// The number the next op follows: the highest sequence number in the room's log. For a room with no ops it is the
    /// floor (see [`Store::seq_floor`]): 0 for a name that never held a file, and for one that was deleted the number a
    /// file made again counts from (ADR-0029), so a client that loads such a name and then writes is contiguous.
    fn latest_seq(&self, room: &str) -> Result<u64, StoreError>;

    /// The number below which this key has no ops: the number of the op before the first one the room's log holds. 0 for
    /// a key that was never deleted. A file made again after a delete numbers its ops above the old head (ADR-0029), so
    /// its floor is one above the head the deleted file had, and a client that holds a number below it holds a number of
    /// a file that is gone: the live replay and the changes page answer it with a resync marker, and `if_seq` below it
    /// conflicts. For a key with no log (a deleted name) it is the floor the next file of that name starts from.
    ///
    /// The provided answer reads the log (the number before the first op, or the head of a log with no ops); an adapter
    /// that keeps a floor beyond its log (a name with no rows) answers it itself.
    fn seq_floor(&self, room: &str) -> Result<u64, StoreError> {
        Ok(match self.ops_after(room, 0, 1)?.first() {
            Some(first) => first.seq.saturating_sub(1),
            None => self.latest_seq(room)?,
        })
    }

    /// At most `limit` ops with a sequence number above `seq`, in order: the first page of the tail. To read
    /// further, call again with the last sequence number returned; an empty page means the tail is done.
    /// `limit` is a page size, so an adapter never loads a whole long log in one call; a `limit` of 0
    /// returns nothing (a caller that loops on pages must pass at least 1).
    fn ops_after(&self, room: &str, seq: u64, limit: usize) -> Result<Vec<StoredOp>, StoreError>;

    /// Keep a snapshot. Refused when it is ahead of the log or not newer than the latest snapshot. The caller
    /// builds the snapshot from the log up to `seq`; the store does not re-check the nodes.
    fn save_snapshot(&mut self, room: &str, snapshot: Snapshot) -> Result<(), StoreError>;

    /// The newest snapshot, if any.
    fn latest_snapshot(&self, room: &str) -> Result<Option<Snapshot>, StoreError>;
}
