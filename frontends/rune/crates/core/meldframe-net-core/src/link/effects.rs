//! The start of a cycle: what the shell queued (the effects of the app layer) and what the sockets said, read into the plan of the
//! cycle, and the drop rules of the connection state.

use super::{Input, Job, Later, Link, Transport};
use crate::steps::resubscribe;
use meldframe_app_model::state::Connection;
use meldframe_app_model::{AccessRequest, Effect};

impl Link {
    /// Begin a cycle: read the queued inputs and socket events into the plan (the load, the ops and the requests that are due).
    /// `false` when the link is stopped: the driver does no request, and [`Link::settle`] ends the loop. The driver then does
    /// [`Link::take_socket_cmds`], the requests of [`Link::next_fetch`] and [`Link::settle`], in that order.
    pub fn begin_cycle(&mut self) -> bool {
        self.prepare();
        !self.stopped
    }

    fn prepare(&mut self) {
        self.poll.in_cycle = 0;
        if std::mem::take(&mut self.load_first) {
            self.load_wanted = true;
        }
        for input in std::mem::take(&mut self.input) {
            match input {
                Input::Effect(effect) => self.effect(effect),
                // The sender has already ended the epoch of the failed request (so the ops queued behind it are not sent before
                // the app sends everything again); only a live connection is lost by it, one the app knows is down is on its
                // way back.
                Input::PostFailed if self.connection == Connection::Live => self.lost(),
                Input::PostFailed => {}
            }
        }
        for (id, event) in std::mem::take(&mut self.events) {
            // A late event of an old socket is ignored.
            if self.socket == Some(id) {
                self.heard(event);
            }
        }
        // A halted app ignores everything but the view: nothing is left to keep alive until the file is loaded again.
        if self.connection == Connection::Halted {
            self.drop_socket();
            self.stop_poll();
            self.waits.clear();
        }
    }

    /// What an effect asks for, read into the plan of the cycle.
    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Subscribe { after_seq } => self.subscribe(after_seq),
            Effect::SendOps { ops } => {
                let epoch = self.epoch;
                self.jobs
                    .extend(ops.into_iter().map(|op| Job { epoch, op }));
            }
            Effect::Reconnect { after_ms } => {
                // The app has taken the connection down: whatever socket or polling there was is not trusted any more.
                self.drop_socket();
                self.stop_poll();
                let now = self.mono();
                self.waits.later(after_ms, Later::Reconnect, |ms| {
                    super::Moment::after(now, ms)
                });
            }
            Effect::WakeAfter { after_ms } => {
                let now = self.mono();
                self.waits
                    .later(after_ms, Later::Tick, |ms| super::Moment::after(now, ms));
            }
            // Nothing in this shell draws a PNG or answers a capture request (it never says it can), and the views redraw from
            // the state.
            Effect::Render { .. }
            | Effect::Raster { .. }
            | Effect::FinishRaster { .. }
            | Effect::FailCapture { .. } => {}
            // The sign-in is a navigation, not a request: the browser leaves for the provider and comes back to this page.
            Effect::Access {
                request: AccessRequest::SignIn {},
            } => self.sign_in = true,
            Effect::Access { request } => {
                if let Some(call) = crate::access::access_call(&request, self.now_ms()) {
                    self.calls.push_back(call);
                }
            }
            other => {
                if let Some(call) = crate::routes::call(&self.file, &other) {
                    self.calls.push_back(call);
                }
            }
        }
    }

    /// A `Subscribe`: load the file first on a link that has not (the load opens no socket, its `Reload` makes the app subscribe
    /// again, from the number of the file it then holds), then follow the transport: ask for the changes after the number on the
    /// polling one, resubscribe on the socket that is open, and open a new socket otherwise.
    fn subscribe(&mut self, after_seq: u64) {
        if !self.loaded {
            self.load_wanted = true;
            return;
        }
        if self.transport == Transport::Poll {
            self.poll_subscribe(after_seq);
            return;
        }
        if self.socket.is_some() && self.connection == Connection::Live {
            // A resync marker or a gap: the stream waits for a subscribe on the same socket.
            let (id, message) = resubscribe(&mut self.sub_id, &self.file, after_seq);
            self.last_sub = Some(id);
            if !self.send(&message) {
                self.lost();
            }
            return;
        }
        // Connecting or reconnecting: whatever socket there was is not trusted any more.
        self.drop_socket();
        self.id += 1;
        self.pending_open = Some(after_seq);
        self.next_ping = Some(self.after_ms(crate::PING_MS));
    }
}
