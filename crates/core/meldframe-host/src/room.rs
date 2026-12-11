//! The room: one total order per file, and the only write entry, [`Room::accept`].

use crate::{Admission, Appended, NewOp, Refusal, Snapshot, Store, StoreError};
use meldframe_core::check::{LoadError, check_file_with};
use meldframe_core::{Limits, apply_doc, apply_planned_doc, normalize_positions_with, plan_doc};
use meldframe_module::{Policy, RiskTier};
use meldframe_protocol::{Command, Doc, Node, NodeKind, Variables};
use std::collections::HashMap;
use std::fmt;

/// Take a snapshot after this many ops (unless `with_snapshot_every` says otherwise).
const SNAPSHOT_EVERY: u64 = 500;

/// How many ops `Room::open` asks the store for at a time when it replays the log.
pub const REPLAY_PAGE: usize = 256;

/// What `accept` did with an op that was not refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accepted {
    pub seq: u64,
    /// False when the key was already applied: `seq` is the first write's and nothing was written.
    pub written: bool,
}

/// A snapshot that could not be saved after its op was written. The op is accepted regardless; this tells
/// the caller (a server logs it) that a restart will replay the log from the older snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotWarning {
    /// The sequence number the snapshot was for.
    pub seq: u64,
    /// The store's error for that save.
    pub error: StoreError,
}

/// Why `accept` or `open` did not succeed.
#[derive(Debug, Clone, PartialEq)]
pub enum RoomError {
    /// The op was refused; nothing was written.
    Refused(Refusal),
    /// The store failed before the op was written, so it was not applied. (A snapshot that fails to save
    /// after the op was written is not an error: see [`Room::snapshot_warning`].)
    Store(StoreError),
    /// The log does not replay: op `seq` was refused by the document core. The log is never edited,
    /// so this needs a person.
    Corrupt { seq: u64 },
    /// The stored snapshot at `seq` fails the whole-file check (a cycle, a duplicate id, a missing parent
    /// and so on; `error.code()` is the stable code). Nothing is repaired and the bytes are kept, so this
    /// needs a person.
    BadSnapshot { seq: u64, error: LoadError },
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoomError::Refused(r) => write!(f, "{r}"),
            RoomError::Store(e) => write!(f, "{e}"),
            RoomError::Corrupt { seq } => write!(f, "the log does not replay at op {seq}"),
            RoomError::BadSnapshot { seq, error } => {
                write!(f, "the snapshot at op {seq} fails the load check: {error}")
            }
        }
    }
}

impl std::error::Error for RoomError {}

impl From<Refusal> for RoomError {
    fn from(r: Refusal) -> Self {
        RoomError::Refused(r)
    }
}

impl From<StoreError> for RoomError {
    fn from(e: StoreError) -> Self {
        RoomError::Store(e)
    }
}

/// One room per file. It owns the file's tree and its store, so `&mut self` gives one total order:
/// the order of `accept` calls is the order of sequence numbers.
#[derive(Debug)]
pub struct Room<S: Store> {
    workspace: String,
    id: String,
    store: S,
    doc: Doc,
    limits: Limits,
    /// Node id to the sequence number of the last op that touched it. A node that is not here was
    /// last touched at `floor` or before.
    touched: HashMap<String, u64>,
    /// The snapshot's sequence number after a restart, 0 otherwise.
    floor: u64,
    /// The number before the first op of this file's log (the store's `seq_floor`): the head of a file with no ops.
    start: u64,
    seq: u64,
    snapshot_every: u64,
    snapshot_failures: u64,
    snapshot_warning: Option<SnapshotWarning>,
}

impl<S: Store> Room<S> {
    /// Open the room of file `id` in `workspace`: load the latest snapshot and replay the log after it.
    pub fn open(
        workspace: impl Into<String>,
        id: impl Into<String>,
        store: S,
    ) -> Result<Self, RoomError> {
        let id = id.into();
        let limits = Limits::default();
        let (mut doc, floor) = match store.latest_snapshot(&id)? {
            Some(mut s) => {
                // As `FileState::try_from_doc` does: the old-file migration (a snapshot from before
                // position keys), then the whole-file check. Only the copy in memory is migrated.
                normalize_positions_with(&mut s.nodes, &limits);
                check_file_with(&s.nodes, &s.variables, &limits)
                    .map_err(|error| RoomError::BadSnapshot { seq: s.seq, error })?;
                (
                    Doc {
                        nodes: s.nodes,
                        vars: s.variables,
                    },
                    s.seq,
                )
            }
            None => (Doc::default(), 0),
        };
        let mut touched = HashMap::new();
        let mut after = floor;
        loop {
            let page = store.ops_after(&id, after, REPLAY_PAGE)?;
            let Some(last) = page.last().map(|op| op.seq) else {
                break;
            };
            // A store that ignores `seq` would return the same page for ever: a hang becomes an error.
            if last <= after {
                return Err(RoomError::Corrupt { seq: last });
            }
            for op in &page {
                apply_doc(&mut doc, &op.command, &limits)
                    .map_err(|_| RoomError::Corrupt { seq: op.seq })?;
                for node in touches(&op.command) {
                    touched.insert(node, op.seq);
                }
            }
            after = last;
        }
        let seq = store.latest_seq(&id)?;
        // A file made again after a delete counts from above the old head: an `if_seq` below that conflicts, as one below a
        // snapshot does, so a read of the deleted file never passes against the new one (ADR-0029).
        let start = store.seq_floor(&id)?;
        let floor = floor.max(start);
        Ok(Room {
            workspace: workspace.into(),
            id,
            store,
            doc,
            limits,
            touched,
            floor,
            start,
            seq,
            snapshot_every: SNAPSHOT_EVERY,
            snapshot_failures: 0,
            snapshot_warning: None,
        })
    }

    /// Save a snapshot after every `n` ops (at least 1).
    pub fn with_snapshot_every(mut self, n: u64) -> Self {
        self.snapshot_every = n.max(1);
        self
    }

    /// The tree after the last accepted op.
    pub fn nodes(&self) -> &[Node] {
        &self.doc.nodes
    }

    /// The collections and variables after the last accepted op.
    pub fn vars(&self) -> &Variables {
        &self.doc.vars
    }

    /// The file id this room serves.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The workspace the file belongs to.
    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    /// The sequence number of the last accepted op: the number the next op follows. For a room with no ops it is the
    /// room's floor, 0 for a name that never held a file and, for one that was deleted, the number a file made again
    /// counts from (ADR-0029), so a client that loads such a room and then writes has no gap.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Whether the room's log holds an op. A room that has none is a file that is not made yet, or one that was made and
    /// not written to, whatever its [`Room::seq`] is.
    pub fn has_ops(&self) -> bool {
        self.seq > self.start
    }

    /// The newest snapshot that could not be saved, with the store's error, or `None` when the last
    /// attempt succeeded (or none was made). A snapshot only shortens the next restart, so a failed save
    /// never fails an op that is already in the log; the next multiple of the interval tries again. The
    /// warning stays set across ops that attempt no save and is cleared only by a save that works.
    pub fn snapshot_warning(&self) -> Option<&SnapshotWarning> {
        self.snapshot_warning.as_ref()
    }

    /// How many snapshots could not be saved in total (never reset, for a metric).
    pub fn snapshot_failures(&self) -> u64 {
        self.snapshot_failures
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// Give the store back, for example to open the room again.
    pub fn into_store(self) -> S {
        self.store
    }

    /// Accept an admitted op. This is the only way to write to a room, and an [`Admission`] only comes from
    /// the gate with its op and permit sealed together (see the crate docs for the compile-fail proof).
    ///
    /// Order of checks: the permit is for this room's workspace; a key
    /// that was applied before is a duplicate (same number, nothing written) when the command is the same
    /// and `invalid` when it is not; every dependency was applied for this actor (applied
    /// keys are never forgotten, they live in the log); `if_seq`; the command itself. A refused op writes
    /// nothing, and its key stays free. `if_seq` compares against the last op that touched the node; after a
    /// restart from a snapshot a node with no later op counts as touched at the snapshot, so an `if_seq`
    /// below the snapshot conflicts (safe, never lets a stale edit through). Adding a child does not count as
    /// touching its parent. A snapshot that fails to save after the write does not fail the op: see
    /// [`Room::snapshot_warning`].
    pub fn accept(&mut self, admission: Admission) -> Result<Accepted, RoomError> {
        let (op, permit) = admission.into_parts();
        // An admission cannot pair an op with another's permit; this holds for every admission.
        debug_assert_eq!(
            permit.key(),
            op.key,
            "an admission pairs an op with another op's permit"
        );
        if permit.workspace() != self.workspace {
            return Err(Refusal::Invalid {
                reason: format!(
                    "the permit is for workspace {}, not {}",
                    permit.workspace(),
                    self.workspace
                ),
            }
            .into());
        }
        let actor = permit.actor();
        if self.store.find(&self.id, actor, &op.key)?.is_some() {
            // The store decides: the same command is a duplicate, another command is a reused key.
            return match self.store.append(
                &self.id,
                NewOp {
                    actor: actor.to_string(),
                    key: op.key.clone(),
                    command: op.command.clone(),
                },
            ) {
                Ok(Appended { seq, written }) => Ok(Accepted { seq, written }),
                Err(StoreError::KeyReused { seq }) => Err(Refusal::Invalid {
                    reason: format!("key {} was used at {seq} for a different command", op.key),
                }
                .into()),
                Err(e) => Err(e.into()),
            };
        }
        for dep in &op.deps {
            if self.store.find(&self.id, actor, dep)?.is_none() {
                return Err(Refusal::DependencyRejected { key: dep.clone() }.into());
            }
        }
        if let Some(if_seq) = op.if_seq {
            for node_id in touches(&op.command) {
                if self.touched.get(&node_id).copied().unwrap_or(self.floor) > if_seq {
                    return Err(Refusal::Conflict { node_id }.into());
                }
            }
        }
        // A delete the gate relaxed was a non-frame leaf at submit; an id can have been reused since.
        if let Command::RemoveNode { id } = &op.command
            && permit.tier() != RiskTier::Delete
            && self.doc.nodes.iter().any(|n| {
                (n.id == *id && n.kind == NodeKind::Frame) || n.parent_id.as_deref() == Some(id)
            })
        {
            return Err(Refusal::Forbidden {
                tier: RiskTier::Delete,
                policy: Policy::Ask,
            }
            .into());
        }
        let pos = plan_doc(&self.doc, &op.command, &self.limits).map_err(Refusal::Apply)?;
        let Appended { seq, written } = self.store.append(
            &self.id,
            NewOp {
                actor: actor.to_string(),
                key: op.key.clone(),
                command: op.command.clone(),
            },
        )?;
        apply_planned_doc(&mut self.doc, &op.command, pos);
        self.seq = seq;
        for node in touches(&op.command) {
            self.touched.insert(node, seq);
        }
        if seq.is_multiple_of(self.snapshot_every) {
            let snapshot = Snapshot {
                seq,
                nodes: self.doc.nodes.clone(),
                variables: self.doc.vars.clone(),
            };
            self.snapshot_warning = match self.store.save_snapshot(&self.id, snapshot) {
                Ok(()) => None,
                Err(error) => {
                    self.snapshot_failures += 1;
                    Some(SnapshotWarning { seq, error })
                }
            };
        }
        Ok(Accepted { seq, written })
    }
}

/// The ids of the nodes a command touches, for `if_seq`. The one count: the batch dry run (`meldframe_host::batch`)
/// calls it, so the dry run and `Room::accept` cannot disagree on which nodes an `ifSeq` guard covers.
pub fn touches(cmd: &Command) -> Vec<String> {
    match cmd {
        Command::UpdateNode { id, .. }
        | Command::RemoveNode { id }
        | Command::Reorder { id, .. } => vec![id.clone()],
        Command::AddNode { node, .. } => vec![node.id.clone()],
        Command::Reparent { id, parent_id, .. } => {
            let mut v = vec![id.clone()];
            v.extend(parent_id.clone());
            v
        }
        other => meldframe_variables::touched(other),
    }
}
