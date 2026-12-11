//! The live connection: connecting, live, dropped, backoff, reconnect and resync, where time arrives as an
//! action payload (`now_ms`, the shell's clock) and nothing here reads a clock.

use crate::app::App;
use crate::document::commands::out_ops;
use crate::document::level::Level;
use crate::effect::Effect;
use crate::event::Event;
use crate::link::retry::Retries;
use crate::link::subscribe::SubscribeRefusal;
use crate::state::{ClientRefusal, Connection};
use meldframe_protocol::Doc;

use crate::link::timing::{ATTEMPT_MS, SILENT_MS};

impl App {
    /// Open the connection for the first time.
    pub(crate) fn start(&mut self, now_ms: u64, fx: &mut Vec<Effect>) {
        self.link.attempt(now_ms);
        self.set_connection(Connection::Connecting);
        fx.push(Effect::Subscribe {
            after_seq: self.replica.seq(),
        });
    }

    /// The shell loaded the file again: the replica starts from the snapshot and the app subscribes from
    /// its number. A bad snapshot changes nothing.
    pub(crate) fn reload(
        &mut self,
        now_ms: u64,
        doc: Doc,
        seq: u64,
        applied: &[String],
        fx: &mut Vec<Effect>,
    ) {
        match self.replica.resync_doc(doc, seq, applied) {
            Ok(dropped) => self.dropped(dropped),
            Err(e) => {
                self.level = Level::Nothing;
                self.events.push(Event::Refused {
                    code: e.code().to_string(),
                });
                return;
            }
        }
        self.review
            .reset(self.replica.base().to_vec(), self.replica.seq());
        self.feed.reset(self.replica.seq());
        self.checkpoints_reset();
        self.retries = Retries::default();
        self.state.client_refusal = None;
        self.link.reloaded();
        self.start(now_ms, fx);
        self.changed(self.replica.actor().to_string(), false, Vec::new(), fx);
    }

    /// The transport is subscribed: the connection is live and everything unconfirmed goes out (again).
    /// The server dedups by key, so an op it already has is harmless.
    pub(crate) fn connected(&mut self, now_ms: u64, fx: &mut Vec<Effect>) {
        self.link.live(now_ms);
        self.set_connection(Connection::Live);
        self.fetched(|f, _| f.connected(now_ms), fx);
        self.checkpoints_connected(fx);
        let ops = out_ops(self.replica.unconfirmed());
        // What the replica queued before is part of `unconfirmed`: do not send it twice.
        self.replica.take_outbox();
        if !ops.is_empty() {
            fx.push(Effect::SendOps { ops });
        }
    }

    /// The connection dropped, or an attempt failed: go offline and ask for a retry after the backoff.
    pub(crate) fn disconnected(&mut self, fx: &mut Vec<Effect>) {
        if matches!(
            self.state.connection,
            Connection::Offline | Connection::Halted
        ) {
            return;
        }
        let after_ms = self.link.failed(self.replica.actor());
        self.set_connection(Connection::Offline);
        fx.push(Effect::Reconnect { after_ms });
        fx.extend(self.connection_lost());
    }

    /// The server turned this client away for good (E8.1.8): the connection halts, so nothing is tried again, and the state
    /// says why. The message is already safe to show (`crate::answers`).
    pub(crate) fn client_refused(&mut self, code: String, message: String) {
        self.state.client_refusal = Some(ClientRefusal { code, message });
        self.set_connection(Connection::Halted);
        self.events.push(Event::ClientRefused {});
    }

    /// The backoff is over: try again from the last confirmed number.
    pub(crate) fn reconnect(&mut self, now_ms: u64, fx: &mut Vec<Effect>) {
        if self.state.connection != Connection::Offline {
            return;
        }
        self.link.attempt(now_ms);
        self.set_connection(Connection::Reconnecting {
            attempt: self.link.failures(),
        });
        fx.push(Effect::Subscribe {
            after_seq: self.replica.seq(),
        });
    }

    /// The shell's timer: a silent connection or a stuck attempt counts as dropped; due retries go out.
    pub(crate) fn tick(&mut self, now_ms: u64, fx: &mut Vec<Effect>) {
        fx.extend(self.access(meldframe_app_model::AccessOp::Tick { now_ms }));
        self.captures_moved(Some(now_ms), fx);
        self.fetched(|f, live| f.tick(now_ms, live), fx);
        self.link.seen(now_ms);
        let silent = self.link.silent_for(now_ms);
        let limit = match self.state.connection {
            Connection::Live => {
                self.link.stable(now_ms);
                SILENT_MS
            }
            Connection::Connecting | Connection::Reconnecting { .. } => ATTEMPT_MS,
            _ => return,
        };
        if silent > limit {
            self.disconnected(fx);
        } else {
            self.send_due_retries(now_ms, fx);
            self.send_due_subscribe(now_ms, fx);
        }
    }

    /// Something arrived from the server.
    pub(crate) fn heard(&mut self, now_ms: u64) {
        if self.state.connection == Connection::Live {
            self.link.heard(now_ms);
        }
    }

    /// Frames after `after_seq` are lost: subscribe again from there.
    pub(crate) fn resubscribe(&mut self, after_seq: u64, fx: &mut Vec<Effect>) {
        self.link.resubscribing(after_seq);
        fx.push(Effect::Subscribe { after_seq });
    }

    /// The server refused the subscribe sent after a marker or a gap (audit finding T14): send it again after the wait,
    /// wait for the marker, or give the connection up (`crate::link::subscribe`). A refusal that answers no subscribe
    /// that is out, or arrives when the connection is not live, is stale and changes nothing.
    pub(crate) fn subscribe_refused(
        &mut self,
        now_ms: u64,
        code: Option<&str>,
        retry_after_ms: Option<u64>,
        fx: &mut Vec<Effect>,
    ) {
        if self.state.connection != Connection::Live {
            return;
        }
        match self
            .link
            .subscribe_refused(code, retry_after_ms, now_ms, self.replica.actor())
        {
            Some(SubscribeRefusal::Retry { after_ms, .. }) => {
                fx.push(Effect::WakeAfter { after_ms })
            }
            Some(SubscribeRefusal::Lost) => self.disconnected(fx),
            Some(SubscribeRefusal::Wait) | None => {}
        }
    }

    /// A refused subscribe whose wait is over goes out again from the number it first asked from.
    fn send_due_subscribe(&mut self, now_ms: u64, fx: &mut Vec<Effect>) {
        if let Some(after_seq) = self.link.take_due_subscribe(now_ms) {
            fx.push(Effect::Subscribe { after_seq });
        }
    }

    /// A gap in the numbers: subscribe again from the last applied number, once until a frame applies.
    pub(crate) fn on_gap(&mut self, fx: &mut Vec<Effect>) {
        if !self.link.is_resubscribing() {
            self.resubscribe(self.replica.seq(), fx);
        }
    }

    /// A frame was applied: the subscribe for a gap did its work.
    pub(crate) fn gap_closed(&mut self) {
        self.link.gap_closed();
    }
}
