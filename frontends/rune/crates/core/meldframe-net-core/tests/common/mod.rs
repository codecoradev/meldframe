//! A fake driver and a fake app for the tests of the link: a clock moved by hand, a socket and a request that are lists, and the few
//! rules of the app layer's connection (`crates/app/meldframe-app/src/app/link.rs`) that the link meets, so a flow reads as a story:
//! a loss is `Disconnected`, which makes the app ask for a `Reconnect` after its wait, which makes it `Subscribe` from the number
//! it holds. The app layer itself is not here: it is in another layer, and its own tests hold those rules.

#![allow(dead_code, reason = "each test file uses the part of the rig it needs")]
#![allow(missing_debug_implementations, reason = "a test rig")]

use meldframe_app_model::state::Connection;
use meldframe_app_model::{Action, Effect, Frame, OutOp};
use meldframe_net_core::link::{Fallback, Fetch, Link, ManualClock, SocketCmd, SocketEvent};
use meldframe_net_core::{Answer, NoAnswer, Output, Problem};
use meldframe_protocol::Command;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const FILE: &str = "f";

/// The wait the fake app asks for after a loss (the real one is a jittered backoff).
pub const BACKOFF_MS: u64 = 1_000;

pub type Reply = Result<Answer, NoAnswer>;

pub struct Rig {
    pub link: Link,
    pub clock: ManualClock,
    pub woke: Arc<AtomicUsize>,
    pub kicked: Rc<Cell<usize>>,
    /// Every socket command the driver was told, in order.
    pub cmds: Vec<SocketCmd>,
    /// Every request the driver made, in order.
    pub fetches: Vec<Fetch>,
    /// The answers the next requests get, oldest first; a request with none left is not answered (`NoAnswer`).
    pub answers: VecDeque<Reply>,
    /// Everything the shell heard, in order.
    pub heard: Vec<Output>,
    /// The app's state, as far as the link can tell.
    pub connection: Connection,
    /// The number of the last op the app holds.
    pub seq: u64,
    pub sleep: Option<u64>,
}

pub fn snapshot(seq: u64) -> Reply {
    Ok((200, format!(r#"{{"seq":{seq},"nodes":[]}}"#)))
}

pub fn changes(seq: u64, events: &[u64], more: bool) -> Reply {
    let events: Vec<String> = events
        .iter()
        .map(|n| {
            format!(
                r#"{{"seq":{n},"actor":"a","key":"k{n}","command":{{"type":"removeNode","id":"x{n}"}}}}"#
            )
        })
        .collect();
    Ok((
        200,
        format!(
            r#"{{"seq":{seq},"events":[{}],"more":{more}}}"#,
            events.join(",")
        ),
    ))
}

pub fn op(key: &str) -> OutOp {
    OutOp {
        key: key.into(),
        command: Command::RemoveNode { id: key.into() },
        deps: Vec::new(),
    }
}

impl Rig {
    pub fn new(fallback: Fallback) -> Rig {
        let clock = ManualClock::new();
        clock.advance(10_000);
        let woke = Arc::new(AtomicUsize::new(0));
        let kicked = Rc::new(Cell::new(0));
        let (w, k) = (woke.clone(), kicked.clone());
        let link = Link::new(
            FILE,
            Rc::new(clock.clone()),
            Arc::new(move || {
                w.fetch_add(1, Ordering::SeqCst);
            }),
            Rc::new(move || k.set(k.get() + 1)),
            fallback,
        );
        Rig {
            link,
            clock,
            woke,
            kicked,
            cmds: Vec::new(),
            fetches: Vec::new(),
            answers: VecDeque::new(),
            heard: Vec::new(),
            connection: Connection::Connecting,
            seq: 0,
            sleep: None,
        }
    }

    /// Queue what the next requests answer.
    pub fn answer(&mut self, replies: impl IntoIterator<Item = Reply>) {
        self.answers.extend(replies);
    }

    /// One cycle of the driver's loop: begin, the socket commands, every request, the settle, the socket commands.
    pub fn cycle(&mut self) {
        if self.link.begin_cycle() {
            self.cmds.extend(self.link.take_socket_cmds());
            while let Some(fetch) = self.link.next_fetch() {
                self.fetches.push(fetch);
                let reply = self.answers.pop_front().unwrap_or(Err(NoAnswer));
                self.link.fetched(reply);
            }
        }
        self.sleep = self.link.settle();
        self.cmds.extend(self.link.take_socket_cmds());
        self.react();
    }

    /// The fake app reads what the shell heard and answers it the way the app layer's connection does.
    fn react(&mut self) {
        for output in self.link.drain() {
            let mut effects = Vec::new();
            let before = self.connection;
            if let Output::Action(action) = &output {
                match action {
                    Action::Disconnected {} => {
                        if !matches!(self.connection, Connection::Offline | Connection::Halted) {
                            self.connection = Connection::Offline;
                            effects.push(Effect::Reconnect {
                                after_ms: BACKOFF_MS,
                            });
                        }
                    }
                    Action::Reconnect { .. } if self.connection == Connection::Offline => {
                        self.connection = Connection::Reconnecting { attempt: 1 };
                        effects.push(Effect::Subscribe {
                            after_seq: self.seq,
                        });
                    }
                    Action::Reload { seq, .. } => {
                        self.seq = *seq;
                        self.connection = Connection::Connecting;
                        effects.push(Effect::Subscribe { after_seq: *seq });
                    }
                    Action::Connected { .. } => self.connection = Connection::Live,
                    Action::Frame {
                        frame: Frame::Event { seq, .. },
                        ..
                    } => self.seq = self.seq.max(*seq),
                    Action::Frame {
                        frame: Frame::Resync { after_seq, .. },
                        ..
                    } => effects.push(Effect::Subscribe {
                        after_seq: (*after_seq).min(self.seq),
                    }),
                    _ => {}
                }
            }
            self.heard.push(output);
            if !effects.is_empty() || self.connection != before {
                self.link.queue(effects, self.connection);
            }
        }
    }

    /// Hand effects to the link as the shell does after a dispatch.
    pub fn effects(&mut self, effects: Vec<Effect>) {
        self.link.queue(effects, self.connection);
    }

    /// The app's state changed to `connection` with no effect.
    pub fn app_is(&mut self, connection: Connection) {
        self.connection = connection;
        self.link.queue(Vec::new(), connection);
    }

    /// Move the clock `ms` and run cycles until nothing more happens now.
    pub fn advance(&mut self, ms: u64) {
        self.clock.advance(ms);
        self.settle_all();
    }

    /// Cycles until a cycle has nothing to do (no request, no new output).
    pub fn settle_all(&mut self) {
        for _ in 0..50 {
            let (fetches, cmds, heard) = (self.fetches.len(), self.cmds.len(), self.heard.len());
            let woke = self.woke.load(Ordering::SeqCst);
            self.cycle();
            let quiet = self.fetches.len() == fetches
                && self.cmds.len() == cmds
                && self.heard.len() == heard
                && self.woke.load(Ordering::SeqCst) == woke
                && self.sleep != Some(0);
            if quiet {
                return;
            }
        }
        panic!("the link did not settle in 50 cycles");
    }

    /// The start of every flow: the first cycle loads the file at `seq`, and the app subscribes from it.
    pub fn start(&mut self, seq: u64) {
        self.answer([snapshot(seq)]);
        self.settle_all();
    }

    /// Say what the socket `id` said.
    pub fn say(&mut self, id: u64, event: SocketEvent) {
        self.link.socket_event(id, event);
        self.settle_all();
    }

    pub fn subscribed(&mut self, id: u64) {
        self.say(
            id,
            SocketEvent::Text(r#"{"type":"subscribed","id":"s","room":"f"}"#.into()),
        );
    }

    /// The ids of the sockets opened so far, with their numbers.
    pub fn opens(&self) -> Vec<(u64, u64)> {
        self.cmds
            .iter()
            .filter_map(|c| match c {
                SocketCmd::Open { id, after } => Some((*id, *after)),
                _ => None,
            })
            .collect()
    }

    pub fn closes(&self) -> Vec<u64> {
        self.cmds
            .iter()
            .filter_map(|c| match c {
                SocketCmd::Close { id } => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// The paths of the requests made so far.
    pub fn paths(&self) -> Vec<String> {
        self.fetches.iter().map(|f| f.path.clone()).collect()
    }

    /// How the shell heard each action, in a word each, oldest first.
    pub fn words(&self) -> Vec<String> {
        self.heard
            .iter()
            .map(|o| match o {
                Output::Action(Action::Connected { .. }) => "connected".to_string(),
                Output::Action(Action::Disconnected {}) => "disconnected".into(),
                Output::Action(Action::Reload { seq, .. }) => format!("reload {seq}"),
                Output::Action(Action::Reconnect { .. }) => "reconnect".into(),
                Output::Action(Action::Tick { .. }) => "tick".into(),
                Output::Action(Action::Frame { frame, .. }) => match frame {
                    Frame::Event { seq, .. } => format!("event {seq}"),
                    Frame::Heartbeat {} => "heartbeat".into(),
                    Frame::Resync {
                        after_seq,
                        latest_seq,
                    } => {
                        format!("resync {after_seq} {latest_seq}")
                    }
                    other => format!("frame {other:?}"),
                },
                Output::Action(other) => format!("action {other:?}"),
                Output::Problem(None) => "ok".into(),
                Output::Problem(Some(Problem::Refused { status })) => format!("refused {status}"),
                Output::Problem(Some(Problem::Server { status })) => format!("server {status}"),
                Output::Asset { id, .. } => format!("asset {id}"),
            })
            .filter(|w| w != "tick")
            .collect()
    }

    /// The words since the last call, then forget them.
    pub fn take_words(&mut self) -> Vec<String> {
        let words = self.words();
        self.heard.clear();
        words
    }
}

/// A shared log, for the tests that watch the order of two things.
pub type Log = Rc<RefCell<Vec<String>>>;
