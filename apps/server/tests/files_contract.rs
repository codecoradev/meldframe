//! The file list (ADR-0029) against the shared contract: the in-memory index and the Postgres one pass the same cases.
//! The Postgres half skips without `DATABASE_URL` (`MELDFRAME_REQUIRE_PG=1` makes that a failure).

#[path = "rooms_common/mod.rs"]
mod common;

use files_store::contract::Harness;
use files_store::{FileError, FileIndex};
use meldframe_host::{NewOp, Store};
use meldframe_protocol::Command;
use meldframe_server::{AnyStore, Backing, PgStore, room_key};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static KEYS: AtomicU64 = AtomicU64::new(0);

fn op() -> NewOp {
    let n = KEYS.fetch_add(1, Ordering::Relaxed);
    NewOp {
        actor: "agent:a".into(),
        key: format!("k{n}"),
        command: Command::RemoveNode {
            id: format!("n{n}"),
        },
    }
}

/// A file is written as the server writes it: the look at the cap first, then the append of each op, which makes the file.
fn write(
    index: &dyn FileIndex,
    mut store: AnyStore,
    ws: &str,
    file: &str,
    n: usize,
) -> Result<(), FileError> {
    index.admits(ws, file)?;
    for _ in 0..n {
        store
            .append(&room_key(ws, file), op())
            .map_err(|e| FileError::Unavailable(e.to_string()))?;
    }
    Ok(())
}

fn seqs(store: &AnyStore, ws: &str, file: &str, after: u64) -> Vec<u64> {
    let ops = store.ops_after(&room_key(ws, file), after, usize::MAX);
    ops.unwrap().into_iter().map(|o| o.seq).collect()
}

struct Memory {
    backing: Backing,
    index: Arc<dyn FileIndex>,
}

fn memory() -> Option<Memory> {
    let backing = Backing::memory();
    let index = backing.files();
    Some(Memory { backing, index })
}

impl Harness for Memory {
    fn index(&self) -> &dyn FileIndex {
        &*self.index
    }
    fn write(&self, ws: &str, file: &str, n: usize) -> Result<(), FileError> {
        write(&*self.index, self.backing.store(), ws, file, n)
    }
    fn log_seq(&self, ws: &str, file: &str) -> u64 {
        self.backing
            .store()
            .latest_seq(&room_key(ws, file))
            .unwrap()
    }
    fn seqs_after(&self, ws: &str, file: &str, after: u64) -> Vec<u64> {
        seqs(&self.backing.store(), ws, file, after)
    }
    fn seq_floor(&self, ws: &str, file: &str) -> u64 {
        self.backing.store().seq_floor(&room_key(ws, file)).unwrap()
    }
}

struct Pg {
    scratch: common::Scratch,
    store: PgStore,
}

fn pg() -> Option<Pg> {
    let scratch = common::fresh()?;
    let store = scratch.store();
    Some(Pg { scratch, store })
}

impl Harness for Pg {
    fn index(&self) -> &dyn FileIndex {
        &self.store
    }
    fn write(&self, ws: &str, file: &str, n: usize) -> Result<(), FileError> {
        write(&self.store, AnyStore::Pg(self.store.clone()), ws, file, n)
    }
    fn log_seq(&self, ws: &str, file: &str) -> u64 {
        let _ = &self.scratch;
        self.store.latest_seq(&room_key(ws, file)).unwrap()
    }
    fn seqs_after(&self, ws: &str, file: &str, after: u64) -> Vec<u64> {
        seqs(&AnyStore::Pg(self.store.clone()), ws, file, after)
    }
    fn seq_floor(&self, ws: &str, file: &str) -> u64 {
        self.store.seq_floor(&room_key(ws, file)).unwrap()
    }
}

mod in_memory {
    use super::*;
    files_store::files_contract!(memory());
}

mod postgres {
    use super::*;
    fn pg_or_skip() -> Option<Pg> {
        let h = pg();
        if h.is_none() {
            eprintln!("SKIPPED: DATABASE_URL is not set");
        }
        h
    }
    files_store::files_contract!(pg_or_skip());
}
