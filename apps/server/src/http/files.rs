//! The file list for the transport (ADR-0029): the four calls of `meldframe_http::files::FileOps`.

use super::{SharedServer, failure_of};
use crate::FileCallError;
use files_store::{Cursor, FileEntry, FileError, Page, Removed, Title};
use meldframe_host::Principal;
use meldframe_http::files::{FileFail, FileOps};
use meldframe_module::Policy;

impl From<FileCallError> for FileFail {
    fn from(e: FileCallError) -> Self {
        match e {
            FileCallError::File(e) => FileFail::Store(e),
            FileCallError::Submit(e) => FileFail::Call(failure_of(&e)),
        }
    }
}

/// The list is read from the index after the server lock is let go (the lock is taken only to clone the handle), so a listing
/// never waits for a write. The three writes hold the lock for the call, as every write of the server does.
impl FileOps for SharedServer {
    fn list(
        &self,
        who: &Principal,
        limit: usize,
        after: Option<&Cursor>,
    ) -> Result<Page, FileFail> {
        let index = self.lock().file_index();
        index
            .list(&who.workspace, limit, after)
            .map_err(FileFail::from)
    }

    fn create(
        &self,
        who: &Principal,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileFail> {
        Ok(self.lock().create_file(who, file, title)?)
    }

    fn rename(
        &self,
        who: &Principal,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileFail> {
        Ok(self.lock().rename_file(who, file, title)?)
    }

    fn delete(&self, who: &Principal, file: &str, policy: Policy) -> Result<Removed, FileFail> {
        Ok(self.lock().delete_file(who, file, policy)?)
    }
}

impl SharedServer {
    /// The one file of the principal's workspace, or `None` (for tests and embedders).
    pub fn file(&self, who: &Principal, file: &str) -> Result<Option<FileEntry>, FileError> {
        let index = self.lock().file_index();
        index.get(&who.workspace, file)
    }
}
