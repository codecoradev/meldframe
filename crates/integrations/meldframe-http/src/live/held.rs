//! What a live connection holds on the hub and the server, released when it ends.

use super::LiveState;
use super::hub::{Conn, LiveHub};
use meldframe_host::Principal;
use meldframe_stream::StreamId;
use std::sync::Arc;

/// What a connection holds on the hub and the server, released when it ends for any reason: a close, an
/// error, a panic, or the task being dropped.
pub(super) struct Held {
    pub(super) s: Arc<LiveState>,
    pub(super) hub: Arc<LiveHub>,
    pub(super) who: Principal,
    pub(super) file: String,
    pub(super) id: StreamId,
    pub(super) conn: Option<Conn>,
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            self.hub.deregister(conn);
        }
        if let Some(h) = &self.hub.hook {
            h.closed(self.id);
        }
        // Close the stream in the background, in a live slot. With none free (the server is stuck), the
        // silent stream is dropped by the timer after `dead_after_ms`.
        if let (Some(slot), Ok(rt)) = (
            self.s.live_slots.take(&self.who),
            tokio::runtime::Handle::try_current(),
        ) {
            let (src, who, file, id) = (
                self.hub.source.clone(),
                self.who.clone(),
                self.file.clone(),
                self.id,
            );
            drop(rt.spawn_blocking(move || {
                let _slot = slot;
                src.unsubscribe(&who, &file, id);
            }));
        }
    }
}
