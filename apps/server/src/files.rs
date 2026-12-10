//! The file list of the server (ADR-0029): what a create, a rename and a delete of a file do to the rooms, the gate, the live streams and the call log.

use crate::Server;
use crate::clock::now;
use crate::error::SubmitError;
use crate::limits;
use files_store::{FileEntry, FileError, FileIndex, Removed, Title};
use meldframe_host::Principal;
use meldframe_host::rooms::RegistryError;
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

    /// Use `files` as the index: a wrapper of [`Server::file_index`] that counts or fails a call (tests and embedders). The
    /// rooms and their stores are the ones the server was made with, so the wrapper must delegate to the index it wraps.
    pub fn with_file_index(mut self, files: Arc<dyn FileIndex>) -> Self {
        self.files = files;
        self
    }

    /// Make an empty file with id `file` in the principal's workspace, with `title` when given. One call-log entry.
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
        self.charge(who)?;
        Ok(self.files.create(&who.workspace, file, title, now())?)
    }

    /// Count a create or a rename in the workspace's minute, with the ops (see `Gate::charge_call`): a burst of them is
    /// limited as a burst of writes is.
    fn charge(&mut self, who: &Principal) -> Result<(), FileCallError> {
        let counted = self.gate.charge_call(&who.workspace);
        counted.map_err(|r| FileCallError::Submit(SubmitError::Refused(r)))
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
            .and_then(|()| self.charge(who))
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
    /// the approval looked at, the room closed, the rows removed (a store that fails gives the approval back, so a
    /// database that is down does not burn a person's answer), the approval spent, the open approvals of the file denied,
    /// the quota given back, the `fileDeleted` frame queued for the open streams, one call-log entry. The server lock is
    /// held for all of it, so no write lands between the steps.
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
        let spent = self
            .approvals
            .begin_file_delete(who, file, policy, at)
            .map_err(SubmitError::from)?;
        let key = room_key(&who.workspace, file);
        self.open_keys.remove(&key);
        self.rooms.close(&key);
        let freed = match self.files.delete(&who.workspace, file) {
            Ok(freed) => freed,
            Err(e) => {
                self.approvals.unspend(spent);
                return Err(e.into());
            }
        };
        self.rooms.remove(&key);
        // What was approved for an op on this file is about the file that is gone: it cannot be spent on a file made again
        // under the same name, and it leaves the pending list.
        self.approvals.deny_open_in_file(&who.workspace, file, at);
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
