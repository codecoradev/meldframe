//! The seam of the file list: what a call answers and the `FileIndex` trait every adapter implements.

use crate::{Cursor, FileError, Title};

/// One file of a listing. It holds no content, no node and no op.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// The file id, the one every route and room carries. It never changes.
    pub id: String,
    /// The title shown beside the id, when one was given.
    pub title: Option<String>,
    /// The number of the file's last op; 0 for a file with none. A file made again after a delete starts above the old head
    /// (ADR-0029), so its numbers never repeat a number of the file that was deleted: a file with no ops can have a `seq`.
    pub seq: u64,
    /// When the file was made, in milliseconds since the Unix epoch.
    pub created_ms: u64,
    /// When the file's last op was written, or `created_ms` when it has none.
    pub updated_ms: u64,
}

/// A page of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Newest first by `(created, id)`.
    pub items: Vec<FileEntry>,
    /// Where the next page starts; `None` when this was the last.
    pub next: Option<Cursor>,
}

/// What a delete freed: the ops of the file and their size as the gate counts it (compact JSON of each command), so the
/// workspace's quota can take them back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Removed {
    pub ops: u64,
    pub bytes: u64,
}

/// The seam. A call blocks, so the server runs it on the blocking pool. Every call is scoped to a workspace: another
/// workspace's files are not seen, renamed or removed.
pub trait FileIndex: std::fmt::Debug + Send + Sync {
    /// The files of a workspace, newest first, after `after` when given; at most `limit` (see [`crate::page_limit`]).
    fn list(
        &self,
        workspace: &str,
        limit: usize,
        after: Option<&Cursor>,
    ) -> Result<Page, FileError>;

    /// One file; `None` when the workspace has no such file.
    fn get(&self, workspace: &str, file: &str) -> Result<Option<FileEntry>, FileError>;

    /// Make a file with no ops. A name that is taken is `Exists` (a file made by its first op counts), a workspace at
    /// [`crate::MAX_FILES_PER_WORKSPACE`] files is `Full`.
    fn create(
        &self,
        workspace: &str,
        file: &str,
        title: Option<&Title>,
        at_ms: u64,
    ) -> Result<FileEntry, FileError>;

    /// Would the first op on this name find a place? `Ok` when the file is there already or the workspace holds fewer than
    /// [`crate::MAX_FILES_PER_WORKSPACE`] files, `Full` otherwise. It makes nothing: the file is made by the first op that
    /// is accepted (the store's append), so an op that is refused leaves no empty file behind. The server asks it under
    /// its own lock, so no other write of the process comes between the look and the append.
    fn admits(&self, workspace: &str, file: &str) -> Result<(), FileError>;

    /// Set the title, or take it away with `None`. `NotFound` when the file is not there.
    fn rename(
        &self,
        workspace: &str,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileError>;

    /// Remove the file and everything kept for it, and say what it freed. `NotFound` when the file is not there.
    fn delete(&self, workspace: &str, file: &str) -> Result<Removed, FileError>;
}
