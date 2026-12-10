//! The connection of a shell to its server, as a machine with no platform in it (E8.4.2): the part of the browser half that decides.
//! It takes what happens (the effects of the app layer, what a socket said, the answer of a request, the time) and says what to do
//! (open or close a socket, write a frame, make a request, wake the shell) and what the shell hears (the actions and problems of
//! [`Output`]). The browser's driver (`meldframe-net-web`) holds the real socket, `fetch` and timers and does what it is told; a
//! native test holds a fake of each and moves the clock by hand, so every rule below is tested without a browser.
//!
//! What it decides, none of it a rule of the editor (when to reconnect, how long to back off, what to send again and which frame
//! means what are the app layer's; this only does what an effect asks and says what happened):
//!
//! - **The load first.** The app layer starts on an empty file, so the first cycle loads it; the load opens no socket, its
//!   `Reload` makes the app subscribe from the number of the file it holds.
//! - **Ops one at a time, in order,** each for the connection (the epoch) it was made for: a failure ends the epoch and the rest
//!   of the cycle is not sent, and the app sends everything unconfirmed again, with the same keys, once it is back.
//! - **The socket,** its subscribe, its ping, and a loss told to the app as `Action::Disconnected` (the backoff is the app's).
//! - **The polling fallback** (see [`Fallback`]): a socket that cannot be had (the upgrade refused or black-holed by a proxy,
//!   `meldframe-net-core::link::poll`) is replaced by asking the changes route for the ops after the last one the app holds, and
//!   the socket is tried again from time to time and taken back when it works. The app layer sees one connection: the same
//!   `Connected`, the same event frames, the same `Disconnected`.
//!
//! One thread, no await in here: the driver calls [`Link::begin_cycle`], does each [`Fetch`] that [`Link::next_fetch`] hands out
//! and gives the answer to [`Link::fetched`], then calls [`Link::settle`], and does the [`SocketCmd`]s after the first and the last.

mod clock;
mod effects;
mod fetches;
mod poll;
mod settle;
mod sockets;

pub use clock::{Clock, ManualClock, Moment};
pub use poll::{
    OP_POLL_MS, POLL_MS, POLLS_PER_CYCLE, PROBE_ATTEMPT_MS, PROBE_FIRST_MS, PROBE_MAX_MS,
};

use crate::request::Method;
use crate::routes::Call;
use crate::{Output, Waits};
use meldframe_app_model::state::Connection;
use meldframe_app_model::{Effect, OutOp};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

/// The waker a shell hands in: the same shape as Rune's `Waker`. Called each time an output is queued.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// How often the app is told the time, so it can notice a silent connection or a stuck attempt.
pub use crate::TICK_MS;

/// When the connection falls back to asking for changes, and whether it may at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fallback {
    /// Whether the changes route may carry the connection. Off, the link only ever uses the socket (the behaviour before the
    /// fallback existed), and a refused upgrade is a connection that never comes up.
    pub polling: bool,
    /// How many attempts at the socket in a row may end before it is subscribed (closed, refused or given up by the app) before
    /// the link polls instead. `0` starts on polling at once (a page told that the network refuses the socket).
    pub after_failures: u32,
}

impl Fallback {
    /// The socket only.
    pub const OFF: Fallback = Fallback {
        polling: false,
        after_failures: 0,
    };
    /// Poll after three socket attempts in a row failed.
    pub const AFTER_THREE: Fallback = Fallback {
        polling: true,
        after_failures: 3,
    };
    /// Poll from the start.
    pub const FROM_THE_START: Fallback = Fallback {
        polling: true,
        after_failures: 0,
    };
}

/// What a socket tells its owner (the driver feeds it to [`Link::socket_event`], tagged with the id the link gave the socket).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketEvent {
    /// A text frame.
    Text(String),
    /// The server closed it, or the handshake was refused (the browser hides which), or it failed after it was open.
    Closed,
    /// An error, or a frame that is not text (a protocol break), or a write the socket could not take.
    Failed,
    /// The browser would not make the socket at all (its constructor threw).
    Refused,
}

/// What the driver does to its sockets, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketCmd {
    /// Open the live socket of the file from `after` on; its events come back tagged `id`.
    Open { id: u64, after: u64 },
    /// Write a text frame on socket `id`.
    Send { id: u64, text: String },
    /// Take socket `id` down now, and ignore what it says from now on.
    Close { id: u64 },
}

/// One request the driver makes: a status and a text come back (or no answer), as [`Link::fetched`] takes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetch {
    pub method: Method,
    /// The path and query, to go after the origin.
    pub path: String,
    pub body: Option<String>,
}

/// What the shell asks for between cycles.
enum Input {
    Effect(Effect),
    /// A request of the ops of the current connection got no answer, and the sender ended that connection's epoch; the loss it
    /// stands for is performed with the inputs of the cycle.
    PostFailed,
}

/// One op of a `SendOps` effect, with the connection it was made for: ops queued for an older connection are not sent (the epoch
/// counts the lost ones).
struct Job {
    epoch: u64,
    op: OutOp,
}

#[derive(Clone, Copy, PartialEq)]
enum Later {
    Reconnect,
    Tick,
}

/// The request that is out, and what its answer is for.
enum InFlight {
    Load,
    Op(Job),
    Call(Call),
    /// A poll made for polling round `round` (a later round ignores it).
    Poll {
        round: u64,
    },
}

/// Which way the connection goes now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Socket,
    Poll,
}

/// The machine. See the module documentation.
pub struct Link {
    file: String,
    clock: Rc<dyn Clock>,
    /// Asks the shell for a frame.
    wake: Waker,
    /// Asks the driver's loop for a cycle now (it ends the loop's sleep).
    kick: Rc<dyn Fn()>,
    fallback: Fallback,
    input: VecDeque<Input>,
    output: VecDeque<Output>,
    /// What the sockets said since the last cycle, each tagged with the socket's id.
    events: VecDeque<(u64, SocketEvent)>,
    /// What the driver is to do to its sockets next.
    cmds: Vec<SocketCmd>,
    /// Counts the lost connections: ops queued for an older one are not sent.
    epoch: u64,
    connection: Connection,
    /// Whether the file was loaded: the app is not given a socket before it holds a snapshot.
    loaded: bool,
    /// The first cycle loads the file: the app has asked for nothing yet and waits for the load to hand it one.
    load_first: bool,
    /// The file is asked for again (a `Subscribe` on a link that has not loaded it).
    load_wanted: bool,
    jobs: VecDeque<Job>,
    calls: VecDeque<Call>,
    in_flight: Option<InFlight>,
    /// The id of the socket that is open, opening or being probed.
    socket: Option<u64>,
    /// The last socket id given out.
    id: u64,
    /// Whether the open socket has been subscribed.
    subscribed: bool,
    last_sub: Option<String>,
    sub_id: u64,
    waits: Waits<Moment, Later>,
    next_tick: Moment,
    next_ping: Option<Moment>,
    /// The number of a socket the next settle opens (after the awaits of its cycle).
    pending_open: Option<u64>,
    /// The shell dropped the link: the loop closes the socket and ends.
    stopped: bool,
    /// An `AccessRequest::SignIn` came: a navigation the driver does (the provider's page cannot be fetched).
    sign_in: bool,
    transport: Transport,
    /// Socket attempts in a row that ended before the socket was subscribed.
    failures: u32,
    poll: poll::Poll,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("file", &self.file)
            .field("connection", &self.connection)
            .field("transport", &self.transport)
            .field("socket", &self.socket)
            .field("epoch", &self.epoch)
            .finish_non_exhaustive()
    }
}

impl Link {
    /// A link to `file` of the server, on the clocks of `clock`. `wake` is called each time an output is queued and `kick` when the
    /// loop should run a cycle now.
    pub fn new(
        file: impl Into<String>,
        clock: Rc<dyn Clock>,
        wake: Waker,
        kick: Rc<dyn Fn()>,
        fallback: Fallback,
    ) -> Link {
        let now = clock.mono_ms();
        let transport = if fallback.polling && fallback.after_failures == 0 {
            Transport::Poll
        } else {
            Transport::Socket
        };
        Link {
            file: file.into(),
            clock,
            wake,
            kick,
            fallback,
            input: VecDeque::new(),
            output: VecDeque::new(),
            events: VecDeque::new(),
            cmds: Vec::new(),
            epoch: 0,
            connection: Connection::Connecting,
            loaded: false,
            load_first: true,
            load_wanted: false,
            jobs: VecDeque::new(),
            calls: VecDeque::new(),
            in_flight: None,
            socket: None,
            id: 0,
            subscribed: false,
            last_sub: None,
            sub_id: 0,
            waits: Waits::new(),
            next_tick: Moment::after(now, TICK_MS),
            next_ping: None,
            pending_open: None,
            stopped: false,
            sign_in: false,
            transport,
            failures: 0,
            poll: poll::Poll::default(),
        }
    }

    /// What the shell hands over after a dispatch: the effects and the connection state after it.
    pub fn queue(&mut self, effects: Vec<Effect>, connection: Connection) {
        self.connection = connection;
        self.input.extend(effects.into_iter().map(Input::Effect));
        self.ask_for_cycle();
    }

    /// Everything queued for the shell since the last call, oldest first.
    pub fn drain(&mut self) -> Vec<Output> {
        self.output.drain(..).collect()
    }

    /// The shell dropped the link: the next cycle closes the socket and ends.
    pub fn stop(&mut self) {
        self.stopped = true;
        self.ask_for_cycle();
    }

    /// Whether the link is stopped (the loop ends at its next look).
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Which way the connection goes now.
    pub fn transport(&self) -> Transport {
        self.transport
    }

    /// The driver tells what socket `id` said. It is read at the next cycle (the loop is asked for one now), and a late event of an
    /// old socket is ignored then.
    pub fn socket_event(&mut self, id: u64, event: SocketEvent) {
        self.events.push_back((id, event));
        (self.kick)();
        (self.wake)();
    }

    /// What the driver is to do to its sockets, in order, since the last call.
    pub fn take_socket_cmds(&mut self) -> Vec<SocketCmd> {
        std::mem::take(&mut self.cmds)
    }

    /// Whether the app asked to sign in since the last call: the driver leaves for the login route (`login_path`), which is a
    /// navigation and not a request, so the link hands out no call for it.
    pub fn take_sign_in(&mut self) -> bool {
        std::mem::take(&mut self.sign_in)
    }

    fn now_ms(&self) -> u64 {
        self.clock.wall_ms()
    }

    fn mono(&self) -> u64 {
        self.clock.mono_ms()
    }

    fn after_ms(&self, ms: u64) -> Moment {
        Moment::after(self.mono(), ms)
    }

    /// A cycle for the loop at once, and a frame for the shell to take what is queued.
    fn ask_for_cycle(&mut self) {
        (self.kick)();
        (self.wake)();
    }

    fn put(&mut self, output: Output) {
        self.output.push_back(output);
        (self.wake)();
    }

    /// What the request for the bytes of one image came to, for the shell to take with the rest of the outputs. A request of its own
    /// kind: it is made beside the loop of the link, not in its order, and the link decides nothing about it.
    pub fn asset(&mut self, id: String, fetched: crate::Fetched) {
        self.put(Output::Asset { id, fetched });
    }

    fn action(&mut self, action: meldframe_app_model::Action) {
        self.put(Output::Action(action));
    }

    fn problem(&mut self, problem: Option<crate::Problem>) {
        self.put(Output::Problem(problem));
    }
}
