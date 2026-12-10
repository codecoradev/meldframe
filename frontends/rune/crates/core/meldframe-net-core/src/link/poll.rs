//! The polling fallback (E8.4.2, box 1). A network between the page and the server can let plain HTTP through and refuse the
//! WebSocket upgrade: a corporate proxy that does not speak it, one that drops it at once, one that holds it open and never
//! answers. The live socket then never comes up and the page is a stale view that cannot send an edit.
//!
//! **When it starts.** After [`Fallback::after_failures`] attempts at the socket in a row that ended before the subscribe was
//! answered (the socket closed or failed first, the browser would not make it, or the app gave the attempt up after its 10
//! seconds), the next `Subscribe` of the app is carried out by asking `GET /v1/files/{file}/changes?after=N` instead of opening a
//! socket. With the app's own backoff that is a few seconds when the upgrade is refused at once and about half a minute when it
//! is black-holed. It never starts while the socket works, and a link that may not poll ([`Fallback::OFF`]) never does.
//!
//! **What it does.** The first answer of a connection is `Connected` for the app; each op after the app's last is a `Frame::Event`
//! and a marker a `Frame::Resync`, so the app layer reads one history whichever way it came and applies its own rules for a repeat
//! and a gap; an answer with no op is a heartbeat, the app's proof of life. The number is the number of the last op fed (the app's
//! `Subscribe` sets it from the number the replica holds; never 0 for a file the app holds), and a page that says more follows is
//! asked for again at once. Otherwise the next poll is [`POLL_MS`] after the last answer, and [`OP_POLL_MS`] after an op of the
//! app was accepted, so its confirmation is not two seconds away. A failed poll is a lost connection: the app backs off, and its
//! next `Subscribe` asks again from the number it holds. Ops are sent as always (one `apply_commands` request each), and the
//! confirming event comes in a poll; the keys make a repeat harmless.
//!
//! **Taking the socket back.** [`PROBE_FIRST_MS`] after polling came up (and doubling up to [`PROBE_MAX_MS`] after each probe that
//! fails), the link opens the socket from the number on the side, while polling goes on. If it is subscribed within
//! [`PROBE_ATTEMPT_MS`] the connection moves to it (the epoch does not move, nothing is resent, the app is told nothing: its
//! connection is one) and polling ends; if it is not, it is closed and nothing else happens. Frames of the probe before its
//! subscribe are not read, so the app never sees an op twice from two sources of one number (and if it did, it is its `Duplicate`).
//! A link that starts on polling ([`Fallback::FROM_THE_START`]) never probes.
//!
//! **What it costs.** One request every [`POLL_MS`] while the file is quiet (about 30 a minute for a page, a small JSON each with
//! a header that says the head), against none on the socket; a page whose tab the browser has put to sleep polls as slowly as the
//! browser runs its timers. A change reaches the page up to [`POLL_MS`] after it was made, against a frame at once. The server
//! reads one page of its log (at most 256 ops) for each request and holds nothing between two.

use super::clock::Moment;
use super::{Link, SocketCmd, SocketEvent, Transport};
use crate::{Action, Heard, hear, of_changes, page_actions};
use meldframe_app_model::Frame;

/// How long after an answer the next poll is made.
pub const POLL_MS: u64 = 2_000;
/// How long after an op of the app was accepted the next poll is made (when none is due sooner).
pub const OP_POLL_MS: u64 = 250;
/// How long after polling comes up the socket is first tried again.
pub const PROBE_FIRST_MS: u64 = 60_000;
/// The longest wait between two probes.
pub const PROBE_MAX_MS: u64 = 600_000;
/// How long a probe may take to be subscribed.
pub const PROBE_ATTEMPT_MS: u64 = 10_000;
/// The most polls one cycle of the driver makes, however many pages the server says follow. A long backlog is drained over several
/// cycles, so what the app queued meanwhile (an op to send, a subscribe, a reconnect, the tick) is read at the start of the next
/// one and is never behind more than this many requests.
pub const POLLS_PER_CYCLE: u32 = 4;

/// What the polling transport remembers.
#[derive(Debug, Default)]
pub(super) struct Poll {
    /// The app asked for a subscribe and no loss has ended it since.
    pub active: bool,
    /// Which time the app subscribed: an answer of an earlier one is for another number and is dropped.
    pub round: u64,
    /// A poll is to be made now.
    pub wanted: bool,
    /// The polls handed out in this cycle (see [`POLLS_PER_CYCLE`]).
    pub in_cycle: u32,
    /// When the next poll is due.
    pub due: Option<Moment>,
    /// The number of the last op fed to the app: the next poll asks after it.
    pub cursor: u64,
    /// The first answer of this connection has come (the app has been told `Connected`).
    pub connected: bool,
    /// A socket is open on the side to see whether the upgrade works now.
    pub probing: bool,
    pub probe_due: Option<Moment>,
    pub probe_deadline: Option<Moment>,
    /// The wait before the probe that is due (0: not set yet).
    pub probe_ms: u64,
}

impl Link {
    /// The link goes over to polling: the next `Subscribe` of the app asks for changes.
    pub(super) fn enter_poll(&mut self) {
        self.transport = Transport::Poll;
        self.poll = Poll::default();
    }

    /// A `Subscribe` on the polling transport: ask for the changes after `after_seq` now. The connection stays as it is when the
    /// app is live (a marker or a gap sent the app back to a number), and starts again when it is not.
    pub(super) fn poll_subscribe(&mut self, after_seq: u64) {
        self.poll.active = true;
        self.poll.round += 1;
        self.poll.cursor = after_seq;
        self.poll.wanted = true;
        self.poll.due = None;
        if self.connection != meldframe_app_model::state::Connection::Live {
            self.poll.connected = false;
        }
    }

    /// The polling of a connection that ended (a loss, the app's reconnect, a halt): no poll is made or read until the next
    /// `Subscribe`. The probe and its schedule are not touched.
    pub(super) fn stop_poll(&mut self) {
        self.poll.active = false;
        self.poll.round += 1;
        self.poll.wanted = false;
        self.poll.due = None;
        self.poll.connected = false;
    }

    /// The request of a poll that is due: the changes after the number.
    pub(super) fn poll_fetch(&mut self) -> Option<super::Fetch> {
        if self.transport != Transport::Poll || !self.poll.active || !self.poll.wanted {
            return None;
        }
        // The rest of a backlog waits for the next cycle, which reads what was queued meanwhile first; the poll stays wanted, so
        // `settle` asks for that cycle at once.
        if self.poll.in_cycle >= POLLS_PER_CYCLE {
            return None;
        }
        self.poll.in_cycle += 1;
        self.poll.wanted = false;
        self.in_flight = Some(super::InFlight::Poll {
            round: self.poll.round,
        });
        Some(super::Fetch {
            method: crate::request::Method::Get,
            path: crate::changes_path(&self.file, self.poll.cursor),
            body: None,
        })
    }

    /// An op of the app was accepted: its confirmation is in the next poll, so the next poll comes soon.
    pub(super) fn poll_after_op(&mut self) {
        if self.transport == Transport::Poll && self.poll.active && !self.poll.wanted {
            let soon = self.after_ms(OP_POLL_MS);
            if self.poll.due.is_none_or(|due| soon < due) {
                self.poll.due = Some(soon);
            }
        }
    }

    /// The answer of a poll of round `round`.
    pub(super) fn poll_answer(
        &mut self,
        round: u64,
        answer: Result<crate::Answer, crate::NoAnswer>,
    ) {
        if round != self.poll.round || self.transport != Transport::Poll || !self.poll.active {
            return;
        }
        let page = match of_changes(answer) {
            Ok(page) => page,
            Err(problem) => {
                self.problem(Some(problem));
                self.lost();
                return;
            }
        };
        let now_ms = self.now_ms();
        if !self.poll.connected {
            self.poll.connected = true;
            self.problem(None);
            self.action(Action::Connected { now_ms });
            self.schedule_probe();
        }
        let more = page.more;
        let (actions, reached) = page_actions(page, self.poll.cursor, now_ms);
        let moved = reached > self.poll.cursor;
        self.poll.cursor = reached;
        // An answer with nothing in it is a heartbeat: the app's silent-connection clock reads any frame.
        if actions.is_empty() {
            self.action(Action::Frame {
                now_ms,
                frame: Frame::Heartbeat {},
            });
        }
        for action in actions {
            self.action(action);
        }
        // What the app does with these (a marker sends it back to another number) happens when the shell has dispatched them, in
        // a later cycle: a `Subscribe` then starts a new round with its own request, which replaces what is set here.
        if more && moved {
            self.poll.wanted = true;
        } else {
            self.poll.due = Some(self.after_ms(POLL_MS));
        }
    }

    /// The first probe, once polling has come up, if the link may probe at all (it has a socket to go back to).
    fn schedule_probe(&mut self) {
        if self.fallback.after_failures > 0 && self.poll.probe_due.is_none() {
            self.poll.probe_ms = PROBE_FIRST_MS;
            self.poll.probe_due = Some(self.after_ms(PROBE_FIRST_MS));
        }
    }

    /// What a poll or a probe has to do when its time comes (part of every settle).
    pub(super) fn poll_housekeeping(&mut self) {
        if self.transport != Transport::Poll {
            return;
        }
        let now = self.mono();
        if self.poll.active && !self.poll.wanted && self.poll.due.is_some_and(|d| d.due_at(now)) {
            self.poll.wanted = true;
            self.poll.due = None;
        }
        if self.poll.probing {
            if self.poll.probe_deadline.is_some_and(|d| d.due_at(now)) {
                self.drop_probe(true);
            }
            return;
        }
        let ready = self.poll.connected
            && self.connection == meldframe_app_model::state::Connection::Live
            && self.socket.is_none()
            && self.poll.probe_due.is_some_and(|d| d.due_at(now));
        if ready {
            self.id += 1;
            let id = self.id;
            self.socket = Some(id);
            self.subscribed = false;
            self.last_sub = None;
            self.poll.probing = true;
            self.poll.probe_deadline = Some(self.after_ms(PROBE_ATTEMPT_MS));
            self.cmds.push(SocketCmd::Open {
                id,
                after: self.poll.cursor,
            });
        }
    }

    /// What the probe socket said: only its subscribe matters.
    pub(super) fn probe_heard(&mut self, event: SocketEvent) {
        match event {
            SocketEvent::Text(text) => {
                if matches!(hear(&text, self.now_ms(), None), Heard::Subscribed) {
                    self.adopt_probe();
                }
            }
            SocketEvent::Closed | SocketEvent::Failed | SocketEvent::Refused => {
                self.drop_probe(true);
            }
            SocketEvent::Gone => self.gone(),
        }
    }

    /// The probe socket is subscribed: the connection moves to it and polling ends. Nothing is resent and the app is told nothing.
    fn adopt_probe(&mut self) {
        self.poll.probing = false;
        self.poll.probe_deadline = None;
        self.poll.probe_due = None;
        self.poll.probe_ms = 0;
        self.transport = Transport::Socket;
        self.failures = 0;
        self.subscribed = true;
        self.next_ping = Some(self.after_ms(crate::PING_MS));
        self.stop_poll();
    }

    /// Close the probe socket. After a failure the next probe is twice as far away (up to [`PROBE_MAX_MS`]).
    pub(super) fn drop_probe(&mut self, failed: bool) {
        if let Some(id) = self.socket.take() {
            self.cmds.push(SocketCmd::Close { id });
        }
        self.subscribed = false;
        self.poll.probing = false;
        self.poll.probe_deadline = None;
        if failed {
            let next = self.poll.probe_ms.max(PROBE_FIRST_MS).saturating_mul(2);
            self.poll.probe_ms = next.min(PROBE_MAX_MS);
            self.poll.probe_due = Some(self.after_ms(self.poll.probe_ms));
        }
    }

    /// A poll is wanted now: the next cycle makes it.
    pub(super) fn poll_wanted(&self) -> bool {
        self.transport == Transport::Poll && self.poll.active && self.poll.wanted
    }

    /// The earliest moment the poll or the probe is due, for the sleep between cycles; `Some(0)` when a poll is wanted now.
    pub(super) fn poll_earliest(&self) -> Option<Moment> {
        if self.transport != Transport::Poll {
            return None;
        }
        let now = self.mono();
        if self.poll.active && self.poll.wanted {
            return Some(Moment::at(now));
        }
        [
            self.poll.due.filter(|_| self.poll.active),
            self.poll.probe_due.filter(|_| !self.poll.probing),
            self.poll.probe_deadline,
        ]
        .into_iter()
        .flatten()
        .min()
    }
}
