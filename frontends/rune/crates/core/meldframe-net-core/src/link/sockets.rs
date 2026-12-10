//! The live socket as the link sees it: what it says, how it is dropped, and how a socket that never comes up (an attempt that ends
//! before the subscribe is answered) is counted towards the fallback to polling.

use super::{Link, SocketCmd, SocketEvent, Transport};
use crate::{Action, Heard, Problem, hear};
use meldframe_protocol::ClientMsg;

impl Link {
    /// Write a message on the socket. `false` when there is none (the caller loses the connection); a socket that cannot take it
    /// reports a failure of its own, which is read at the next cycle.
    pub(super) fn send(&mut self, message: &ClientMsg) -> bool {
        match (self.socket, serde_json::to_string(message)) {
            (Some(id), Ok(text)) => {
                self.cmds.push(SocketCmd::Send { id, text });
                true
            }
            _ => false,
        }
    }

    /// What the live socket (or the socket that probes whether it works again) said.
    pub(super) fn heard(&mut self, event: SocketEvent) {
        if self.poll.probing {
            self.probe_heard(event);
            return;
        }
        match event {
            SocketEvent::Text(text) => match hear(&text, self.now_ms(), self.last_sub.as_deref()) {
                Heard::Subscribed => {
                    self.subscribed = true;
                    self.failures = 0;
                    self.problem(None);
                    let now_ms = self.now_ms();
                    self.action(Action::Connected { now_ms });
                }
                Heard::Do(action) => self.action(action),
                Heard::Lost => self.lost(),
                Heard::Ignore => {}
            },
            SocketEvent::Closed | SocketEvent::Failed => self.lost(),
            SocketEvent::Gone => self.gone(),
            // The browser refused to make the socket (its constructor threw): the failure the native driver tells with a problem
            // and a lost connection, so the app backs off and tries again. Ignored, the page stayed at "Connecting" for ever.
            SocketEvent::Refused => {
                self.problem(Some(Problem::Server { status: 0 }));
                self.lost();
            }
        }
    }

    /// Forget the socket and close it; what it says from now on is ignored. Requests queued or in flight belong to the connection
    /// that is gone: the app sends everything again, with the same keys, once it is back. A socket that never came to be
    /// subscribed counts as a failed attempt, and the link may poll instead (`Fallback`).
    pub(super) fn drop_socket(&mut self) {
        self.epoch += 1;
        if self.poll.probing {
            // A probe is not the connection: it fails on its own account.
            self.drop_probe(true);
        }
        if let Some(id) = self.socket.take() {
            self.cmds.push(SocketCmd::Close { id });
            if !self.subscribed {
                self.socket_failed();
            }
        }
        self.subscribed = false;
        self.last_sub = None;
        self.next_ping = None;
        // An attempt that was asked for and not yet opened is gone with the rest.
        self.pending_open = None;
    }

    /// The connection is lost for the app: drop the socket and the polling and tell it.
    pub(super) fn lost(&mut self) {
        self.drop_socket();
        self.stop_poll();
        self.action(Action::Disconnected {});
    }

    /// The server ended the stream because the file was deleted: tell the app, which halts, and keep no socket or poll of the file.
    pub(super) fn gone(&mut self) {
        if self.poll.probing {
            self.drop_probe(false);
        } else {
            self.drop_socket();
        }
        self.stop_poll();
        self.action(Action::Files {
            op: meldframe_app_model::FilesOp::Deleted {},
        });
    }

    /// An attempt at the socket ended before it was subscribed. After enough of them in a row the link polls instead, if it may.
    fn socket_failed(&mut self) {
        self.failures = self.failures.saturating_add(1);
        if self.fallback.polling
            && self.transport == Transport::Socket
            && self.failures >= self.fallback.after_failures
        {
            self.enter_poll();
        }
    }

    /// Open the socket a subscribe asked for.
    pub(super) fn socket_housekeeping(&mut self) {
        if let Some(after) = self.pending_open.take() {
            let id = self.id;
            self.socket = Some(id);
            self.subscribed = false;
            self.last_sub = None;
            self.cmds.push(SocketCmd::Open { id, after });
        }
    }
}
