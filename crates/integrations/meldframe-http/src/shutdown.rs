//! The shutdown signal one server shares between its accept loop and its WebSockets.
//!
//! A [`Shutdown`] is a flag that is set once and never cleared. The accept loop stops accepting when it is set, and
//! every WebSocket that is open (the submit socket and the live socket) sends a close frame with code 1001 ("going
//! away") and ends, so its client starts its reconnect at once and not after a silence limit. A clone of the handle
//! goes into [`crate::Config::shutdown`] and into [`crate::serve_with_shutdown`]; a server that never triggers it
//! behaves as if it did not exist.

use axum::extract::ws::{CloseFrame, Message};
use std::sync::Arc;
use tokio::sync::watch;

/// The reason a socket is given when the server shuts down; a client may show it.
const REASON: &str = "the server is shutting down, reconnect";

/// The close code of a server that is going away (RFC 6455, 1001).
const GOING_AWAY: u16 = 1001;

/// The reason a socket is given when its client did not read what was sent to it in time.
const SLOW_REASON: &str = "the client did not read in time, reconnect";

/// The close code of a client that is dropped because it did not read (1013, "try again later").
const TRY_AGAIN: u16 = 1013;

/// A shutdown flag shared by clones. See the module documentation.
#[derive(Clone)]
pub struct Shutdown {
    flag: Arc<watch::Sender<bool>>,
}

impl std::fmt::Debug for Shutdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shutdown")
            .field("triggered", &self.is_triggered())
            .finish()
    }
}

impl Default for Shutdown {
    fn default() -> Self {
        Self::new()
    }
}

impl Shutdown {
    /// A flag that is not set.
    pub fn new() -> Self {
        Shutdown {
            flag: Arc::new(watch::channel(false).0),
        }
    }

    /// Set the flag; every clone sees it, and a call to [`Shutdown::triggered`] made later returns at once.
    pub fn trigger(&self) {
        self.flag.send_replace(true);
    }

    /// Whether the flag is set.
    pub fn is_triggered(&self) -> bool {
        *self.flag.borrow()
    }

    /// Returns when the flag is set (at once if it already is).
    pub async fn triggered(&self) {
        let mut seen = self.flag.subscribe();
        // The sender lives in `self`, so the channel is never closed while this waits.
        let _ = seen.wait_for(|set| *set).await;
    }

    /// The frame that ends a socket: once the flag is set a close with code 1001 and a reason; else, when the
    /// socket ends because a send to its client did not complete (`slow`), a close with code 1013 and a reason;
    /// else a plain close.
    pub(crate) fn close_frame(&self, slow: bool) -> Message {
        let (code, reason) = if self.is_triggered() {
            (GOING_AWAY, REASON)
        } else if slow {
            (TRY_AGAIN, SLOW_REASON)
        } else {
            return Message::Close(None);
        };
        Message::Close(Some(CloseFrame {
            code,
            reason: reason.into(),
        }))
    }
}
