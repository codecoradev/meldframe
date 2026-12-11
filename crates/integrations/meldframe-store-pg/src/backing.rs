//! Where the files are kept: in memory, or in Postgres through [`PgStore`]. The server picks one with [`Backing`].

mod memory_files;

pub use memory_files::MemoryFiles;

use crate::{PgStore, split_room_key};
use meldframe_host::{Appended, MemoryStore, NewOp, Snapshot, Store, StoreError, StoredOp};
use std::sync::{Arc, Mutex};

/// The store of one room. The registry hands every room its own `AnyStore`; clones of one backing share
/// the same durable state, which is how a closed file comes back with its content.
#[derive(Debug)]
pub enum AnyStore {
    Memory(Arc<Mutex<MemoryStore>>),
    Pg(PgStore),
}

/// Which durable state the server's rooms use.
#[derive(Debug, Clone)]
pub enum Backing {
    /// All files in memory for the life of the process (the default; a restart loses them).
    Memory(Arc<Mutex<MemoryStore>>),
    /// All files in Postgres. Connect once and pass the store: each room gets a clone of it.
    Postgres(PgStore),
}

impl Backing {
    pub fn memory() -> Self {
        Backing::Memory(Arc::new(Mutex::new(MemoryStore::with_clock(wall_ms))))
    }

    /// Postgres when `DATABASE_URL` is set and not empty (applying the migrations), memory otherwise.
    pub fn from_env() -> Result<Self, StoreError> {
        Self::from_env_sized(crate::DEFAULT_POOL_SIZE)
    }

    /// Like [`Backing::from_env`], with a Postgres pool of at most `pool_size` connections (memory ignores it).
    pub fn from_env_sized(pool_size: u32) -> Result<Self, StoreError> {
        match std::env::var("DATABASE_URL").ok().filter(|u| !u.is_empty()) {
            Some(url) => Ok(Backing::Postgres(PgStore::connect_sized(&url, pool_size)?)),
            None => Ok(Backing::memory()),
        }
    }

    /// End the Postgres pool, if there is one (see [`PgStore::close`]); memory has nothing to end.
    pub fn close(&self) {
        if let Backing::Postgres(p) = self {
            p.close();
        }
    }

    /// The critique lists of the files (E5.4): in Postgres with the files, else in memory (a restart loses them).
    pub fn reviews(&self) -> Arc<dyn design_review::ReviewStore> {
        match self {
            Backing::Memory(m) => {
                let store = Arc::new(design_review::MemoryReviews::default());
                let own = store.clone();
                forget_with(m, move |ws, file| own.forget(ws, file));
                store
            }
            Backing::Postgres(p) => Arc::new(p.clone()),
        }
    }

    /// The batch headers of the files (E5.1): in Postgres with the files, else in memory (a restart loses them).
    pub fn batches(&self) -> Arc<dyn activity_store::activity::BatchStore> {
        match self {
            Backing::Memory(m) => {
                let store = Arc::new(activity_store::activity::MemoryBatches::default());
                let own = store.clone();
                forget_with(m, move |ws, file| own.forget(ws, file));
                store
            }
            Backing::Postgres(p) => Arc::new(p.clone()),
        }
    }

    /// The checkpoints of the files (E5.3, ADR-0023): in Postgres with the files, else in memory (a restart loses them).
    pub fn checkpoints(&self) -> Arc<dyn activity_store::checkpoints::CheckpointStore> {
        match self {
            Backing::Memory(m) => {
                let store = Arc::new(activity_store::checkpoints::MemoryCheckpoints::default());
                let own = store.clone();
                forget_with(m, move |ws, file| {
                    own.forget(ws, file);
                });
                store
            }
            Backing::Postgres(p) => Arc::new(p.clone()),
        }
    }

    /// The file list (ADR-0029): the rows of the files in Postgres, or the rooms of the in-memory store. Call it after the
    /// stores beside the log (`batches`, `checkpoints`, `reviews`) are made, as the server does: a file that is deleted
    /// tells the ones made before it to drop their rows.
    pub fn files(&self) -> Arc<dyn files_store::FileIndex> {
        match self {
            Backing::Memory(m) => Arc::new(MemoryFiles::new(m.clone())),
            Backing::Postgres(p) => Arc::new(p.clone()),
        }
    }

    /// The store of one room: a clone of the backing, so rooms of one backing share its durable state.
    pub fn store(&self) -> AnyStore {
        match self {
            Backing::Memory(m) => AnyStore::Memory(m.clone()),
            Backing::Postgres(p) => AnyStore::Pg(p.clone()),
        }
    }
}

/// Milliseconds since the Unix epoch: the clock the in-memory store stamps its files with.
fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Tell `forget` the workspace and name of every file the in-memory store removes from now on.
fn forget_with(
    store: &Arc<Mutex<MemoryStore>>,
    forget: impl Fn(&str, &str) + Send + Sync + 'static,
) {
    if let Ok(mut store) = store.lock() {
        store.on_remove(Box::new(move |room| {
            if let Some((workspace, file)) = split_room_key(room) {
                forget(workspace, file);
            }
        }));
    }
}

fn poisoned<T>(_: T) -> StoreError {
    StoreError::Unavailable("the in-memory store lock is poisoned".into())
}

impl Store for AnyStore {
    fn append(&mut self, room: &str, op: NewOp) -> Result<Appended, StoreError> {
        match self {
            AnyStore::Memory(m) => m.lock().map_err(poisoned)?.append(room, op),
            AnyStore::Pg(p) => p.append(room, op),
        }
    }

    fn find(&self, room: &str, actor: &str, key: &str) -> Result<Option<u64>, StoreError> {
        match self {
            AnyStore::Memory(m) => m.lock().map_err(poisoned)?.find(room, actor, key),
            AnyStore::Pg(p) => p.find(room, actor, key),
        }
    }

    fn latest_seq(&self, room: &str) -> Result<u64, StoreError> {
        match self {
            AnyStore::Memory(m) => m.lock().map_err(poisoned)?.latest_seq(room),
            AnyStore::Pg(p) => p.latest_seq(room),
        }
    }

    fn seq_floor(&self, room: &str) -> Result<u64, StoreError> {
        match self {
            AnyStore::Memory(m) => m.lock().map_err(poisoned)?.seq_floor(room),
            AnyStore::Pg(p) => p.seq_floor(room),
        }
    }

    fn ops_after(&self, room: &str, seq: u64, limit: usize) -> Result<Vec<StoredOp>, StoreError> {
        match self {
            AnyStore::Memory(m) => m.lock().map_err(poisoned)?.ops_after(room, seq, limit),
            AnyStore::Pg(p) => p.ops_after(room, seq, limit),
        }
    }

    fn save_snapshot(&mut self, room: &str, snapshot: Snapshot) -> Result<(), StoreError> {
        match self {
            AnyStore::Memory(m) => m.lock().map_err(poisoned)?.save_snapshot(room, snapshot),
            AnyStore::Pg(p) => p.save_snapshot(room, snapshot),
        }
    }

    fn latest_snapshot(&self, room: &str) -> Result<Option<Snapshot>, StoreError> {
        match self {
            AnyStore::Memory(m) => m.lock().map_err(poisoned)?.latest_snapshot(room),
            AnyStore::Pg(p) => p.latest_snapshot(room),
        }
    }
}
