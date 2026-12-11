//! The look at the limit of files before the first op of a file, which exists only with the cargo feature `files` (ADR-0029).

use crate::error::SubmitError;
use files_store::{FileError, FileIndex, MAX_FILES_PER_WORKSPACE};
use meldframe_host::rooms::RegistryError;
use meldframe_host::{Refusal, RoomError, StoreError};

/// The look at the limit before the first op of a file (ADR-0029): called for a file whose head is 0, before the gate counts
/// the batch. A workspace at the limit gets `files_full` and nothing is counted or written; nothing is made either, the file
/// comes to exist with the first op the room accepts. The limit is part of the feature: a build without the list has no way to
/// delete a file, so it keeps no limit that nothing could free.
pub(crate) fn admit_file(
    files: &dyn FileIndex,
    workspace: &str,
    file: &str,
) -> Result<(), SubmitError> {
    match files.admits(workspace, file) {
        Ok(()) => Ok(()),
        Err(FileError::Full) => Err(SubmitError::Refused(Refusal::FilesFull {
            limit: MAX_FILES_PER_WORKSPACE as u64,
        })),
        Err(e) => Err(SubmitError::Rooms(RegistryError::Room(RoomError::Store(
            StoreError::Unavailable(e.to_string()),
        )))),
    }
}
