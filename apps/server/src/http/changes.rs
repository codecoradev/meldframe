//! The changes after a number for the transport (`GET /v1/files/{file}/changes`): the room read under the lock, opened for the
//! call when it is closed.

use super::{SharedServer, failure_of};
use meldframe_host::rooms::RegistryError;
use meldframe_host::{Principal, RoomError};
use meldframe_http::Failure;
use meldframe_http::changes::{Changes, changes_of};
use meldframe_protocol::ChangesPage;

/// The token decides the workspace, so a principal never reads another workspace's file.
impl Changes for SharedServer {
    fn changes(
        &self,
        who: &Principal,
        file: &str,
        after: u64,
    ) -> Result<Option<ChangesPage>, Failure> {
        self.with_open_room(who, file, |r| changes_of(r, after))?
            .map_err(|e| failure_of(&RegistryError::Room(RoomError::Store(e)).into()))
    }
}
