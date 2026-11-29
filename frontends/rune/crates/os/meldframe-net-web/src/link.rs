//! The decisions of the browser client, with no browser in them. A [`Link`] is told what happened (an effect of the app layer, an
//! answer, a frame, a close, a timer) and answers with the [`Cmd`]s the browser glue must carry out. It holds the state those
//! decisions need and nothing else: the socket it expects events from, the queue of ops, the epoch that tells a request of a lost
//! connection from a current one. So all of it runs, and is tested, natively.
//!
//! It keeps no editor rule. When to reconnect, how long to back off, what to send again and which frame means what are the app
//! layer's; the link does what an effect asks and says what happened as an action, as the native driver of `meldframe-net` does,
//! and as `packages/web-transport/src/shell.ts` does for the TypeScript client.

use meldframe_app_model::state::Connection;
use meldframe_app_model::wire::Wire;
use meldframe_app_model::{Action, Effect, OutOp};
use meldframe_net_core::{
    Answer, Call, Heard, Loaded, NoAnswer, Output, Problem, call, hear, live_path, op_body,
    ops_path,
};
use meldframe_protocol::ClientMsg;
use std::collections::VecDeque;

/// The header on an answer the page's own server made up because the Meldframe server did not answer (it was down, the request
/// timed out, a reused socket was reset): the proxy's 502, 503 and 504 carry it, and the glue gives such an answer to
/// [`answer_of`].
pub const PROXY_FAILURE_HEADER: &str = "x-meldframe-proxy";
const PROXY_FAILURE: &str = "unreachable";

/// What a response means to the link: its status and text, or no answer when the page's server says the Meldframe server did not
/// answer. Without this a dead server behind the proxy reads as a refusal of the op (`502`), which the app layer retries, ahead of
/// the ops that depend on it, and after three refusals rolls the edit back; as no answer it is a lost connection, the epoch ends,
/// the queue clears and the app sends the unconfirmed ops again, in order, with the same keys, once it is back.
pub fn answer_of(
    status: u16,
    proxy_failure: Option<&str>,
    text: String,
) -> Result<Answer, NoAnswer> {
    match proxy_failure {
        Some(PROXY_FAILURE) => Err(NoAnswer),
        _ => Ok((status, text)),
    }
}

/// Whether a file name can be a path segment: the browser reads `..` (and `%2e%2e`) as the parent path, so a name made only of
/// dots cannot be addressed, and the page's own check (`target`) refuses it too.
fn addressable(file: &str) -> bool {
    !file.is_empty() && !file.bytes().all(|b| b == b'.')
}

/// A timer the app asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Later {
    Reconnect,
    Tick,
}

/// What the glue must do.
#[derive(Debug)]
pub enum Cmd {
    /// `GET` the snapshot; the answer goes to [`Link::loaded`].
    Load { path: String },
    /// Open the live socket; its events go to [`Link::opened`], [`Link::heard`] and [`Link::closed`] with this `id`.
    OpenSocket { id: u64, path: String },
    /// Close the socket and ignore what it says from now on.
    CloseSocket,
    /// Write a text frame on the open socket; a socket that cannot take it goes to [`Link::send_failed`].
    SendText(String),
    /// `POST` one op; the answer, or the lack of one, goes to [`Link::posted`] with `epoch` and `key`.
    Post {
        epoch: u64,
        key: String,
        path: String,
        body: String,
    },
    /// One request that is not an op: its answer is `call.answer`, its failure `call.failure`; the glue hands the action to
    /// the app.
    Request(Call),
    /// Call [`Link::fire`] with `what` after `after_ms`.
    After { after_ms: u64, what: Later },
    /// Forget the timers set by `After`.
    CancelTimers,
    /// Something for the shell.
    Out(Output),
}

/// Ops of a connection that is gone are dropped, and the app sends the unconfirmed ones again: the queue never holds more than
/// what the app layer holds unconfirmed (its own cap, `Replica::DEFAULT_MAX_PENDING`).
#[derive(Debug)]
struct Job {
    epoch: u64,
    op: OutOp,
}

#[derive(Debug)]
pub struct Link {
    file: String,
    connection: Connection,
    /// Whether the file was loaded: the app is not given a socket before it holds a snapshot.
    loaded: bool,
    loading: bool,
    /// The socket events are expected from, and whether it is open.
    socket: Option<u64>,
    open: bool,
    ids: u64,
    last_sub: Option<String>,
    sub_id: u64,
    /// Counts lost connections: ops queued for an older one are not sent.
    epoch: u64,
    queue: VecDeque<Job>,
    posting: bool,
}

impl Link {
    pub fn new(file: &str) -> Link {
        Link {
            file: file.to_string(),
            connection: Connection::Connecting,
            loaded: false,
            loading: false,
            socket: None,
            open: false,
            ids: 0,
            last_sub: None,
            sub_id: 0,
            epoch: 0,
            queue: VecDeque::new(),
            posting: false,
        }
    }

    /// Begin: fetch the file.
    pub fn start(&mut self) -> Vec<Cmd> {
        self.load()
    }

    fn load(&mut self) -> Vec<Cmd> {
        if self.loading {
            return Vec::new();
        }
        if !addressable(&self.file) {
            return vec![
                Cmd::Out(Output::Problem(Some(Problem::Server { status: 400 }))),
                Cmd::Out(Output::Action(Action::Disconnected {})),
            ];
        }
        self.loading = true;
        vec![Cmd::Load {
            path: meldframe_net_core::snapshot_path(&self.file),
        }]
    }

    /// The answer to a [`Cmd::Load`]. A failure is told as a problem and as a lost connection, so the app's own backoff decides
    /// when to try again (its next `Subscribe` loads the file first).
    pub fn loaded(&mut self, result: Result<Loaded, Problem>, now_ms: u64) -> Vec<Cmd> {
        self.loading = false;
        match result {
            Ok(file) => {
                self.loaded = true;
                let mut cmds = vec![Cmd::Out(Output::Problem(None))];
                cmds.extend(
                    file.actions(now_ms)
                        .into_iter()
                        .map(|a| Cmd::Out(Output::Action(a))),
                );
                cmds
            }
            Err(problem) => vec![
                Cmd::Out(Output::Problem(Some(problem))),
                Cmd::Out(Output::Action(Action::Disconnected {})),
            ],
        }
    }

    /// The effects of a dispatch and the connection state after it.
    pub fn sync(&mut self, effects: Vec<Effect>, connection: Connection) -> Vec<Cmd> {
        let before = std::mem::replace(&mut self.connection, connection);
        let mut cmds = Vec::new();
        for effect in effects {
            self.effect(effect, &mut cmds);
        }
        // A halted app ignores everything but the view: nothing is left to keep alive until the file is loaded again. A live
        // connection the app found silent is dropped too: a socket kept until the next `Subscribe` would go on pinging.
        if self.connection == Connection::Halted
            || (self.connection == Connection::Offline && before == Connection::Live)
        {
            self.drop_socket(&mut cmds);
        }
        if self.connection == Connection::Halted {
            cmds.push(Cmd::CancelTimers);
        }
        cmds
    }

    fn effect(&mut self, effect: Effect, cmds: &mut Vec<Cmd>) {
        match effect {
            Effect::Subscribe { after_seq } => self.subscribe(after_seq, cmds),
            Effect::SendOps { ops } => {
                let epoch = self.epoch;
                self.queue
                    .extend(ops.into_iter().map(|op| Job { epoch, op }));
                self.pump(cmds);
            }
            Effect::Reconnect { after_ms } => {
                // The app has taken the connection down: whatever socket there was is not trusted any more.
                self.drop_socket(cmds);
                cmds.push(Cmd::After {
                    after_ms,
                    what: Later::Reconnect,
                });
            }
            Effect::WakeAfter { after_ms } => cmds.push(Cmd::After {
                after_ms,
                what: Later::Tick,
            }),
            // Nothing in this shell draws a PNG or answers a capture request (it never says it can), and the views redraw
            // from the state.
            Effect::Render { .. }
            | Effect::Raster { .. }
            | Effect::FinishRaster { .. }
            | Effect::FailCapture { .. } => {}
            other => cmds.extend(call(&self.file, &other).map(Cmd::Request)),
        }
    }

    fn subscribe(&mut self, after_seq: u64, cmds: &mut Vec<Cmd>) {
        if !self.loaded {
            return cmds.extend(self.load());
        }
        if self.socket.is_some() && self.connection == Connection::Live {
            // A resync marker or a gap: the stream waits for a subscribe on the same socket.
            return self.resubscribe(after_seq, cmds);
        }
        // Connecting or reconnecting: whatever socket there was is not trusted any more.
        self.drop_socket(cmds);
        self.ids += 1;
        self.socket = Some(self.ids);
        cmds.push(Cmd::OpenSocket {
            id: self.ids,
            path: live_path(&self.file, after_seq),
        });
    }

    fn resubscribe(&mut self, after_seq: u64, cmds: &mut Vec<Cmd>) {
        self.sub_id += 1;
        let id = format!("s{}", self.sub_id);
        self.last_sub = Some(id.clone());
        self.send(
            &ClientMsg::Subscribe {
                id,
                room: self.file.clone(),
                since_seq: Some(after_seq),
            },
            cmds,
        );
    }

    /// Write a message on the socket; a socket that cannot take it is lost.
    fn send(&mut self, message: &ClientMsg, cmds: &mut Vec<Cmd>) {
        match serde_json::to_string(message) {
            Ok(text) if self.open => cmds.push(Cmd::SendText(text)),
            _ => self.lost(cmds),
        }
    }

    /// The keep-alive: a JSON ping on an open socket (the glue calls it every [`meldframe_net_core::PING_MS`]).
    pub fn ping(&mut self) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        if self.open {
            self.send(&ClientMsg::Ping {}, &mut cmds);
        }
        cmds
    }

    /// The socket `id` opened.
    pub fn opened(&mut self, id: u64) {
        if self.socket == Some(id) {
            self.open = true;
        }
    }

    /// A text frame of the socket `id`.
    pub fn heard(&mut self, id: u64, text: &str, now_ms: u64) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        if self.socket != Some(id) {
            return cmds;
        }
        match hear(text, now_ms, self.last_sub.as_deref()) {
            Heard::Subscribed => {
                cmds.push(Cmd::Out(Output::Problem(None)));
                cmds.push(Cmd::Out(Output::Action(Action::Connected { now_ms })));
            }
            Heard::Do(action) => cmds.push(Cmd::Out(Output::Action(action))),
            Heard::Lost => self.lost(&mut cmds),
            Heard::Ignore => {}
        }
        cmds
    }

    /// The socket `id` closed or failed. A browser does not say why a handshake failed (a refused token is a close with no
    /// code), so a socket that never opened is told as an answer that did not come; the token is judged by the REST load.
    pub fn closed(&mut self, id: u64) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        if self.socket != Some(id) {
            return cmds;
        }
        if !self.open {
            cmds.push(Cmd::Out(Output::Problem(Some(Problem::Server {
                status: 0,
            }))));
        }
        self.lost(&mut cmds);
        cmds
    }

    /// A frame the socket could not take.
    pub fn send_failed(&mut self) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        self.lost(&mut cmds);
        cmds
    }

    /// A timer set by [`Cmd::After`] ran out.
    pub fn fire(&self, what: Later, now_ms: u64) -> Vec<Cmd> {
        let action = match what {
            Later::Reconnect => Action::Reconnect { now_ms },
            Later::Tick => Action::Tick { now_ms },
        };
        vec![Cmd::Out(Output::Action(action))]
    }

    /// Send the next op if none is on its way: one request per op, in order, as the later ops depend on the earlier ones.
    fn pump(&mut self, cmds: &mut Vec<Cmd>) {
        while !self.posting {
            let Some(job) = self.queue.pop_front() else {
                return;
            };
            // The connection was lost: the app sends everything again.
            if job.epoch != self.epoch {
                continue;
            }
            self.posting = true;
            cmds.push(Cmd::Post {
                epoch: job.epoch,
                key: job.op.key.clone(),
                path: ops_path(&self.file),
                body: op_body(&job.op),
            });
        }
    }

    /// The answer to a [`Cmd::Post`]: `Ok` with the status and text, or `Err` when nothing came back.
    pub fn posted(
        &mut self,
        epoch: u64,
        key: String,
        result: Result<(u16, String), ()>,
        now_ms: u64,
    ) -> Vec<Cmd> {
        self.posting = false;
        let mut cmds = Vec::new();
        match result {
            // The live event confirms an accepted op.
            Ok((200, _)) => {}
            // Anything else is a refusal: the app layer reads the body (it may come from a proxy).
            Ok((status, body)) => cmds.push(Cmd::Out(Output::Action(Action::Wire {
                wire: Wire::OpRefused {
                    now_ms,
                    key,
                    status,
                    body,
                },
            }))),
            // The later ops depend on this one: stop, and the app sends every unconfirmed op again. A failure of an epoch that
            // was already over says nothing about the current connection; only a live one is lost by it, one the app already
            // knows is down is on its way back.
            Err(()) => {
                if epoch == self.epoch {
                    self.epoch += 1;
                    self.queue.clear();
                    if self.connection == Connection::Live {
                        self.lost(&mut cmds);
                    }
                }
            }
        }
        self.pump(&mut cmds);
        cmds
    }

    /// Forget the socket and close it; what it says from now on is ignored.
    fn drop_socket(&mut self, cmds: &mut Vec<Cmd>) {
        // Requests queued or in flight belong to the connection that is gone: the app sends everything again, with the same
        // keys, once it is back.
        self.epoch += 1;
        self.queue.clear();
        if self.socket.take().is_some() {
            cmds.push(Cmd::CloseSocket);
        }
        self.open = false;
        self.last_sub = None;
    }

    /// The connection is lost for the app: drop the socket and tell it.
    fn lost(&mut self, cmds: &mut Vec<Cmd>) {
        self.drop_socket(cmds);
        cmds.push(Cmd::Out(Output::Action(Action::Disconnected {})));
    }
}
