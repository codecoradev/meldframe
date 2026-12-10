//! The file list over the in-memory store (ADR-0029): a room of the [`MemoryStore`] is a file, stamped by the store's clock, and the
//! list reads the rooms of a workspace through the same key `PgStore` uses. A delete removes the room, which tells the hooks the
//! backing registered, so the batch headers, checkpoints and critique lists of the file go with it as the cascade does in Postgres.

use crate::{room_key, split_room_key};
use files_store::{
    Cursor, FileEntry, FileError, FileIndex, MAX_FILES_PER_WORKSPACE, Page, Removed, Title,
};
use meldframe_host::{MemoryStore, RoomMeta};
use std::sync::{Arc, Mutex, MutexGuard};

/// The file list of a [`crate::Backing::Memory`]: a handle on the same store the rooms use.
#[derive(Debug, Clone)]
pub struct MemoryFiles(Arc<Mutex<MemoryStore>>);

impl MemoryFiles {
    pub fn new(store: Arc<Mutex<MemoryStore>>) -> Self {
        MemoryFiles(store)
    }

    fn store(&self) -> Result<MutexGuard<'_, MemoryStore>, FileError> {
        self.0
            .lock()
            .map_err(|_| FileError::Unavailable("the in-memory store lock is poisoned".into()))
    }
}

fn entry(file: &str, m: RoomMeta) -> FileEntry {
    FileEntry {
        id: file.to_owned(),
        title: m.title,
        seq: m.seq,
        created_ms: m.created_ms,
        updated_ms: m.updated_ms.max(m.created_ms),
    }
}

/// The files of `workspace` in the store, newest first by `(created, id)` with the ids in byte order.
fn of_workspace(store: &MemoryStore, workspace: &str) -> Vec<FileEntry> {
    let mut all: Vec<FileEntry> = store
        .room_metas()
        .filter_map(|(key, m)| {
            let (ws, file) = split_room_key(key)?;
            (ws == workspace).then(|| entry(file, m))
        })
        .collect();
    all.sort_by(|a, b| {
        b.created_ms
            .cmp(&a.created_ms)
            .then_with(|| b.id.cmp(&a.id))
    });
    all
}

impl FileIndex for MemoryFiles {
    fn list(
        &self,
        workspace: &str,
        limit: usize,
        after: Option<&Cursor>,
    ) -> Result<Page, FileError> {
        let all = of_workspace(&*self.store()?, workspace);
        let mut items: Vec<FileEntry> = all
            .into_iter()
            .filter(|e| {
                after.is_none_or(|c| {
                    e.created_ms < c.created_ms || (e.created_ms == c.created_ms && e.id < c.id)
                })
            })
            .take(limit.saturating_add(1))
            .collect();
        let more = items.len() > limit;
        items.truncate(limit);
        let next = items.last().filter(|_| more).map(|e| Cursor {
            created_ms: e.created_ms,
            id: e.id.clone(),
        });
        Ok(Page { items, next })
    }

    fn get(&self, workspace: &str, file: &str) -> Result<Option<FileEntry>, FileError> {
        let store = self.store()?;
        Ok(store
            .room_meta(&room_key(workspace, file))
            .map(|m| entry(file, m)))
    }

    fn create(
        &self,
        workspace: &str,
        file: &str,
        title: Option<&Title>,
        at_ms: u64,
    ) -> Result<FileEntry, FileError> {
        let mut store = self.store()?;
        let room = room_key(workspace, file);
        if store.room_meta(&room).is_some() {
            return Err(FileError::Exists);
        }
        if of_workspace(&store, workspace).len() >= MAX_FILES_PER_WORKSPACE {
            return Err(FileError::Full);
        }
        store.ensure_room(&room, at_ms);
        store.set_room_title(&room, title.map(|t| t.as_str().to_owned()));
        let made = store.room_meta(&room).map(|m| entry(file, m));
        made.ok_or_else(|| FileError::Unavailable("the room is gone".into()))
    }

    fn ensure(&self, workspace: &str, file: &str, at_ms: u64) -> Result<bool, FileError> {
        let mut store = self.store()?;
        let room = room_key(workspace, file);
        if store.room_meta(&room).is_some() {
            return Ok(false);
        }
        if of_workspace(&store, workspace).len() >= MAX_FILES_PER_WORKSPACE {
            return Err(FileError::Full);
        }
        Ok(store.ensure_room(&room, at_ms))
    }

    fn rename(
        &self,
        workspace: &str,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileError> {
        let mut store = self.store()?;
        let room = room_key(workspace, file);
        if !store.set_room_title(&room, title.map(|t| t.as_str().to_owned())) {
            return Err(FileError::NotFound);
        }
        let named = store.room_meta(&room).map(|m| entry(file, m));
        named.ok_or(FileError::NotFound)
    }

    fn delete(&self, workspace: &str, file: &str) -> Result<Removed, FileError> {
        let gone = self.store()?.remove_room(&room_key(workspace, file));
        gone.map(|m| Removed {
            ops: m.seq,
            bytes: m.bytes,
        })
        .ok_or(FileError::NotFound)
    }
}
