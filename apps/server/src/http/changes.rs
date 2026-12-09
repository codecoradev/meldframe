//! The changes after a number for the transport (`GET /v1/files/{file}/changes`): the log read from the store, with no room opened.

use super::{SharedServer, failure_of};
use crate::SubmitError;
use meldframe_host::rooms::RegistryError;
use meldframe_host::{Principal, RoomError};
use meldframe_http::Failure;
use meldframe_http::changes::{Changes, changes_of};
use meldframe_protocol::ChangesPage;

/// The token decides the workspace, so a principal never reads another workspace's file. The server lock is held only to make the
/// store handle (a clone of the backing): the read of the log is made after it is let go, and it opens no room, so a poll of a closed
/// file restores no snapshot, replays no op and spends no slot, and a workspace at its room limit polls as before.
impl Changes for SharedServer {
    fn changes(
        &self,
        who: &Principal,
        file: &str,
        after: u64,
    ) -> Result<Option<ChangesPage>, Failure> {
        let (store, key) = self
            .lock()
            .log_of(&who.workspace, file)
            .map_err(|e| failure_of(&SubmitError::Rooms(e)))?;
        changes_of(&store, &key, after)
            .map_err(|e| failure_of(&RegistryError::Room(RoomError::Store(e)).into()))
    }
}
