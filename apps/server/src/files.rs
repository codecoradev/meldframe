//! The file list of the server (ADR-0029): what a create, a rename and a delete of a file do to the rooms, the gate, the live streams and the call log.

use crate::Server;
use crate::clock::now;
use crate::error::SubmitError;
use crate::limits;
use files_store::{FileEntry, FileError, FileIndex, MAX_FILES_PER_WORKSPACE, Removed, Title};
use meldframe_host::rooms::RegistryError;
use meldframe_host::{Principal, Refusal, RoomError, StoreError};
use meldframe_module::Policy;
use meldframe_protocol::ServerMsg;
use meldframe_store_pg::room_key;
use std::sync::Arc;

/// The tool names the call log and the registry know the four calls by.
const CREATE: &str = "create_file";
const RENAME: &str = "rename_file";
const DELETE: &str = "delete_file";

/// Why a call of the file list failed: the store's answer, or the call itself (an approval, a refusal).
#[derive(Debug)]
pub enum FileCallError {
    File(FileError),
    Submit(SubmitError),
}

impl From<FileError> for FileCallError {
    fn from(e: FileError) -> Self {
        FileCallError::File(e)
    }
}

impl From<SubmitError> for FileCallError {
    fn from(e: SubmitError) -> Self {
        FileCallError::Submit(e)
    }
}

impl From<RegistryError> for FileCallError {
    fn from(e: RegistryError) -> Self {
        FileCallError::Submit(SubmitError::Rooms(e))
    }
}

impl FileCallError {
    /// The code written to the call log: the store's, or the submit error's.
    pub fn code(&self) -> &'static str {
        match self {
            FileCallError::File(e) => e.code(),
            FileCallError::Submit(e) => e.code(),
        }
    }
}

impl Server {
    /// The index of files this server keeps (the same one every call below uses).
    pub fn file_index(&self) -> Arc<dyn FileIndex> {
        self.files.clone()
    }

    /// Make an empty file named `file` in the principal's workspace, with `title` when given. One call-log entry.
    pub fn create_file(
        &mut self,
        who: &Principal,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileCallError> {
        let done = self.create_file_unlogged(who, file, title);
        self.record_call_code(
            CREATE,
            file,
            who,
            done.as_ref().err().map(FileCallError::code),
        );
        done
    }

    fn create_file_unlogged(
        &mut self,
        who: &Principal,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileCallError> {
        limits::valid_names(&who.workspace, file)?;
        Ok(self.files.create(&who.workspace, file, title, now())?)
    }

    /// Set or take away the title of `file`. One call-log entry.
    pub fn rename_file(
        &mut self,
        who: &Principal,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileCallError> {
        let done = limits::valid_names(&who.workspace, file)
            .map_err(FileCallError::from)
            .and_then(|()| Ok(self.files.rename(&who.workspace, file, title)?));
        self.record_call_code(
            RENAME,
            file,
            who,
            done.as_ref().err().map(FileCallError::code),
        );
        done
    }

    /// Delete `file` and everything kept for it (ADR-0029); final. `policy` is what the caller's principal reads for the
    /// delete tool: `Auto` for a person, `Ask` for an agent that holds the Delete tier (it opens an approval and is
    /// refused until the person answers, then the same call goes through once), `Deny` for one that does not. The order is:
    /// the approval, the room closed, the rows removed, the quota given back, the `fileDeleted` frame queued for the open
    /// streams, one call-log entry. The server lock is held for all of it, so no write lands between the steps.
    pub fn delete_file(
        &mut self,
        who: &Principal,
        file: &str,
        policy: Policy,
    ) -> Result<Removed, FileCallError> {
        let done = self.delete_file_unlogged(who, file, policy);
        self.record_call_code(
            DELETE,
            file,
            who,
            done.as_ref().err().map(FileCallError::code),
        );
        done
    }

    fn delete_file_unlogged(
        &mut self,
        who: &Principal,
        file: &str,
        policy: Policy,
    ) -> Result<Removed, FileCallError> {
        limits::valid_names(&who.workspace, file)?;
        let at = now();
        // A file the workspace does not have is a 404 before an approval is opened for it.
        if self.files.get(&who.workspace, file)?.is_none() {
            return Err(FileError::NotFound.into());
        }
        self.approvals.prune(at);
        self.approvals
            .submit_file_delete(who, file, policy, at)
            .map_err(SubmitError::from)?;
        let key = room_key(&who.workspace, file);
        self.open_keys.remove(&key);
        self.rooms.close(&key);
        let freed = self.files.delete(&who.workspace, file)?;
        self.gate.release(&who.workspace, freed.ops, freed.bytes);
        // The last frame of every stream of the file: the sockets send it and close (4404 `file_deleted`).
        self.live.publish_ephemeral(
            &key,
            None,
            ServerMsg::FileDeleted {
                room: file.to_owned(),
            },
        );
        Ok(freed)
    }
}

/// The implicit creation of a file by its first op (ADR-0029): called when the gate admitted a batch for a file whose head is
/// 0, before the room accepts it. A workspace at the limit gets `files_full`, and nothing is written.
pub(crate) fn ensure_file(
    files: &dyn FileIndex,
    workspace: &str,
    file: &str,
    at: u64,
) -> Result<(), SubmitError> {
    match files.ensure(workspace, file, at) {
        Ok(_) => Ok(()),
        Err(FileError::Full) => Err(SubmitError::Refused(Refusal::FilesFull {
            limit: MAX_FILES_PER_WORKSPACE as u64,
        })),
        Err(e) => Err(SubmitError::Rooms(RegistryError::Room(RoomError::Store(
            StoreError::Unavailable(e.to_string()),
        )))),
    }
}
