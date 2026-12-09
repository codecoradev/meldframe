//! The machine of the browser half (wasm only): the state, the loop task and what the shell and
//! the socket closures call. Everything here runs on the one thread the browser gives the app, and
//! no borrow of the machine crosses an await: a cycle reads what it needs at once, awaits its
//! requests, and writes the answers back through short `with` calls.

use crate::Waker;
use crate::config::WebConfig;
use crate::socket::{Event, Socket};

impl TextSocket for Socket {
    fn send_text(&self, text: String) -> bool {
        self.send(text)
    }
}
use crate::clock::Moment;
use crate::timer::{Sleeper, now_ms};
use meldframe_app_model::state::Connection;
use meldframe_app_model::wire::Wire;
use meldframe_app_model::{AccessRequest, Action, Effect, OutOp};
use meldframe_net_core::{
    Call, TextSocket, access_call, call as effect_call, resubscribe, send_on,
};
use meldframe_net_core::{Heard, NoAnswer, Output, PING_MS, Problem, TICK_MS, hear, of_load};
use meldframe_protocol::ClientMsg;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use wasm_bindgen_futures::spawn_local;

/// What the shell asks for between cycles.
enum Input {
    Effect(Effect),
    /// A request of the ops of the current connection got no answer, and the sender ended that
    /// connection's epoch; the loss it stands for is performed with the inputs of the cycle.
    PostFailed,
}

/// One op of a `SendOps` effect, with the connection it was made for: ops queued for an older
/// connection are not sent (the epoch counts the lost ones, as the native sender does).
struct Job {
    epoch: u64,
    op: OutOp,
}

#[derive(Clone, Copy, PartialEq)]
enum Later {
    Reconnect,
    Tick,
}

/// The plan of one cycle, read at once from the queued inputs (no borrow across an await).
#[derive(Default)]
struct Cycle {
    /// The file is asked for (`Subscribe` on a half that has not loaded it).
    load: bool,
    /// The ops to send, in order, each with the epoch it was made for.
    jobs: Vec<Job>,
    /// The requests behind the effects that are not an op.
    calls: Vec<Call>,
}

/// The state of the half.
pub(crate) struct Machine {
    /// Which half this is (`WebNet::start` hands one out; the loop and the shell carry it).
    gen_id: u64,
    config: WebConfig,
    input: VecDeque<Input>,
    output: VecDeque<Output>,
    /// What the sockets said since the last cycle, each tagged with the socket's id.
    events: VecDeque<(u64, Event)>,
    wake: Waker,
    sleeper: Rc<Sleeper>,
    /// Counts the lost connections: ops queued for an older one are not sent.
    epoch: Arc<std::sync::atomic::AtomicU64>,
    connection: Connection,
    /// Whether the file was loaded: the app is not given a socket before it holds a snapshot.
    loaded: bool,
    /// The first cycle loads the file, as the native driver's first act does: the app has asked
    /// for nothing yet (it starts on an empty file) and waits for the load to hand it one.
    load_first: bool,
    socket: Option<Socket>,
    id: u64,
    last_sub: Option<String>,
    sub_id: u64,
    waits: meldframe_net_core::Waits<Moment, Later>,
    next_tick: Moment,
    next_ping: Option<Moment>,
    /// The cursor of a socket the next settle opens (after the awaits of its cycle).
    pending_open: Option<u64>,
    /// A socket said `Closed` or `Failed`: the next settle performs the loss.
    socket_lost: bool,
    /// The shell dropped the half: the loop closes the socket and ends.
    stopped: bool,
}

thread_local! {
    /// The machine of the half that owns the page now. A half that starts while another is
    /// finishing takes the slot; the old task sees a generation that is not its own and ends
    /// without writing anything.
    static MACHINE: RefCell<Option<Machine>> = const { RefCell::new(None) };
}

/// Run `f` on the machine of the generation `gen_id`. A call of a half that is gone (its page tore it
/// down, or another took the slot) reads and writes nothing.
pub(crate) fn with<R>(gen_id: u64, f: impl FnOnce(&mut Machine) -> R) -> Option<R> {
    MACHINE.with(|m| {
        let mut slot = m.borrow_mut();
        match slot.as_mut() {
            Some(machine) if machine.gen_id == gen_id => Some(f(machine)),
            _ => None,
        }
    })
}

/// Start the half: take the slot, make the machine, spawn the loop task. A task of an earlier half
/// (a page that opens the app again) ends at its next look.
pub(crate) fn start(gen_id: u64, config: WebConfig, wake: Waker) {
    let sleeper = Rc::new(Sleeper::new());
    MACHINE.with(|m| {
        *m.borrow_mut() = Some(Machine::new(gen_id, config, wake, Rc::clone(&sleeper)));
    });
    spawn_local(loop_::run(gen_id));
}

/// What the shell hands over after a dispatch: the effects and the connection state after it.
pub(crate) fn queue(gen_id: u64, effects: Vec<Effect>, connection: Connection) {
    let _ = with(gen_id, |m| {
        m.connection = connection;
        m.input.extend(effects.into_iter().map(Input::Effect));
        m.ask_for_cycle();
    });
}

/// What the half has for the shell since the last call, oldest first.
pub(crate) fn drain(gen_id: u64) -> Vec<Output> {
    with(gen_id, |m| m.output.drain(..).collect()).unwrap_or_default()
}

/// The shell dropped the half: the loop closes the socket and ends.
pub(crate) fn stop(gen_id: u64) {
    let _ = with(gen_id, |m| {
        m.stopped = true;
        m.ask_for_cycle();
    });
}

impl Machine {
    fn new(gen_id: u64, config: WebConfig, wake: Waker, sleeper: Rc<Sleeper>) -> Machine {
        Machine {
            gen_id,
            config,
            input: VecDeque::new(),
            output: VecDeque::new(),
            events: VecDeque::new(),
            wake,
            sleeper,
            epoch: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            connection: Connection::Connecting,
            loaded: false,
            load_first: true,
            socket: None,
            id: 0,
            last_sub: None,
            sub_id: 0,
            waits: meldframe_net_core::Waits::new(),
            next_tick: Moment::after_ms(TICK_MS),
            next_ping: None,
            pending_open: None,
            socket_lost: false,
            stopped: false,
        }
    }

    /// A short sleep until the cycle is asked for again (a wake ends it at once), and a frame for
    /// the shell to take what is queued.
    fn ask_for_cycle(&mut self) {
        self.sleeper.wake_now();
        (self.wake)();
    }

    fn put(&mut self, output: Output) {
        self.output.push_back(output);
        (self.wake)();
    }

    fn action(&mut self, action: Action) {
        self.put(Output::Action(action));
    }

    fn problem(&mut self, problem: Option<Problem>) {
        self.put(Output::Problem(problem));
    }

    /// What the queued inputs and socket events ask for, as the plan of one cycle, and the drop
    /// rules of the connection state.
    fn prepare(&mut self) -> Cycle {
        let before = self.connection;
        let mut cycle = Cycle {
            load: std::mem::take(&mut self.load_first),
            ..Cycle::default()
        };
        for input in std::mem::take(&mut self.input) {
            match input {
                Input::Effect(effect) => self.effect(&mut cycle, effect),
                // The sender has already ended the epoch of the failed request (so the ops queued
                // behind it are not sent before the app sends everything again); only a live
                // connection is lost by it, one the app knows is down is on its way back.
                Input::PostFailed if self.connection == Connection::Live => self.lost(),
                Input::PostFailed => {}
            }
        }
        for (id, event) in std::mem::take(&mut self.events) {
            // A late event of an old socket is ignored, as the native driver ignores it.
            if self.socket.as_ref().is_some_and(|s| s.id == id) {
                self.heard(event);
            }
        }
        // A halted app ignores everything but the view: nothing is left to keep alive until the
        // file is loaded again. A live connection the app found silent is dropped too: a socket
        // kept until the next `Subscribe` would go on pinging.
        if self.connection == Connection::Halted
            || (self.connection == Connection::Offline && before == Connection::Live)
        {
            self.drop_socket();
        }
        if self.connection == Connection::Halted {
            self.waits.clear();
        }
        cycle
    }

    /// What an effect asks for, read into the plan of the cycle.
    fn effect(&mut self, cycle: &mut Cycle, effect: Effect) {
        match effect {
            Effect::Subscribe { after_seq } => self.subscribe(cycle, after_seq),
            Effect::SendOps { ops } => {
                let epoch = self.epoch.load(Ordering::SeqCst);
                cycle
                    .jobs
                    .extend(ops.into_iter().map(|op| Job { epoch, op }));
            }
            Effect::Reconnect { after_ms } => {
                // The app has taken the connection down: whatever socket there was is not trusted
                // any more.
                self.drop_socket();
                self.waits
                    .later(after_ms, Later::Reconnect, Moment::after_ms);
            }
            Effect::WakeAfter { after_ms } => {
                self.waits.later(after_ms, Later::Tick, Moment::after_ms)
            }
            // Nothing in this shell draws a PNG or answers a capture request (it never says it
            // can), and the views redraw from the state.
            Effect::Render { .. }
            | Effect::Raster { .. }
            | Effect::FinishRaster { .. }
            | Effect::FailCapture { .. } => {}
            // The sign-in is a navigation, not a request: the browser leaves for the provider and comes back to this page.
            Effect::Access {
                request: AccessRequest::SignIn {},
            } => crate::signin::leave(),
            Effect::Access { request } => {
                if let Some(call) = access_call(&request, now_ms()) {
                    cycle.calls.push(call);
                }
            }
            other => {
                if let Some(call) = effect_call(&self.config.file, &other) {
                    cycle.calls.push(call);
                }
            }
        }
    }

    /// A `Subscribe`: load the file first on a half that has not (as the native driver does: the
    /// load opens no socket, its `Reload` makes the app subscribe again, from the cursor of the
    /// file it then holds), resubscribe on the socket that is open, and open a new socket
    /// otherwise.
    fn subscribe(&mut self, cycle: &mut Cycle, after_seq: u64) {
        if !self.loaded {
            cycle.load = true;
            return;
        }
        if self.socket.is_some() && self.connection == Connection::Live {
            // A resync marker or a gap: the stream waits for a subscribe on the same socket.
            let (id, message) = resubscribe(&mut self.sub_id, &self.config.file, after_seq);
            self.last_sub = Some(id);
            if !send_on(self.socket.as_ref(), &message) {
                self.lost();
            }
            return;
        }
        // Connecting or reconnecting: whatever socket there was is not trusted any more.
        self.drop_socket();
        self.id += 1;
        self.pending_open = Some(after_seq);
        self.next_ping = Some(Moment::after_ms(PING_MS));
    }

    /// Open the socket a subscribe asked for, or perform the loss a socket reported.
    fn socket_housekeeping(&mut self) {
        if let Some(after) = self.pending_open.take() {
            let id = self.id;
            let gen_id = self.gen_id;
            let wake = self.wake.clone();
            let tell = Arc::new(move |event: Event| {
                // The machine of this generation; a half that is gone takes nothing.
                // The loop is woken too: the event is read at its next cycle, not at the end of
                // the tick it sleeps.
                let told = with(gen_id, |m| {
                    m.events.push_back((id, event));
                    m.sleeper.wake_now();
                });
                if told.is_some() {
                    wake();
                }
            });
            self.socket = Socket::open(&self.config, after, id, tell);
            if self.socket.is_none() {
                // The browser refused to make the socket (its constructor threw): that is the
                // failure the native driver tells with `Event::Failed`, a problem and a lost
                // connection, so the app backs off and tries again. Ignored, the page stayed at
                // "Connecting" for ever.
                self.problem(Some(Problem::Server { status: 0 }));
                self.socket_lost = true;
            }
        }
        if self.socket_lost {
            self.socket_lost = false;
            self.lost();
        }
    }

    fn heard(&mut self, event: Event) {
        match event {
            Event::Text(text) => match hear(&text, now_ms(), self.last_sub.as_deref()) {
                Heard::Subscribed => {
                    self.problem(None);
                    self.action(Action::Connected { now_ms: now_ms() });
                }
                Heard::Do(action) => self.action(action),
                Heard::Lost => self.lost(),
                Heard::Ignore => {}
            },
            Event::Closed | Event::Failed => self.lost(),
        }
    }

    /// Forget the socket and close it; what it says from now on is ignored.
    fn drop_socket(&mut self) {
        // Requests queued or in flight belong to the connection that is gone: the app sends
        // everything again, with the same keys, once it is back.
        self.epoch.fetch_add(1, Ordering::SeqCst);
        if let Some(socket) = self.socket.take() {
            socket.close();
        }
        self.last_sub = None;
        self.next_ping = None;
    }

    /// The connection is lost for the app: drop the socket and tell it.
    fn lost(&mut self) {
        self.drop_socket();
        self.action(Action::Disconnected {});
    }

    /// The answer of the load: the file (an empty one for a 404), or what is wrong with reaching
    /// the server. A failure is told as a problem and as a lost connection, so the app's own
    /// backoff decides when to try again (its next `Subscribe` loads the file first).
    fn loaded_answer(&mut self, answer: Result<(u16, String), NoAnswer>) {
        let outcome = of_load(answer, now_ms());
        // A load opens no socket, whichever asked for it: its `Reload` makes the app subscribe
        // from the cursor of the file it now holds, and that `Subscribe` opens the one socket.
        self.loaded |= outcome.loaded;
        self.problem(outcome.problem);
        for action in outcome.actions {
            self.action(action);
        }
    }

    /// The answer of one op: `true` when the sender must stop. A failure ends the connection's
    /// epoch (the later ops of the cycle depend on this one), and the app sends every unconfirmed
    /// op again.
    fn op_answer(
        &mut self,
        epoch: u64,
        op: OutOp,
        answer: Result<(u16, String), NoAnswer>,
    ) -> bool {
        match answer {
            // The live event confirms an accepted op.
            Ok((200, _)) => false,
            // Anything else is a refusal: the app layer reads the body (it may come from a proxy).
            Ok((status, text)) => {
                self.action(Action::Wire {
                    wire: Wire::OpRefused {
                        now_ms: now_ms(),
                        key: op.key,
                        status,
                        body: text,
                    },
                });
                false
            }
            Err(NoAnswer) => {
                // End the epoch here, before the next job is looked at (the next cycle could send
                // it first, ahead of the op it depends on). A failure of an epoch that was already
                // over says nothing about the current connection.
                if self
                    .epoch
                    .compare_exchange(epoch, epoch + 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    self.input.push_back(Input::PostFailed);
                    self.ask_for_cycle();
                }
                true
            }
        }
    }

    /// Housekeeping after the awaits of a cycle: run what is due, keep the ping alive, open the
    /// socket a subscribe asked for, and say how long the loop may sleep. `None` ends the loop
    /// (the shell dropped the half).
    fn settle(&mut self) -> Option<u64> {
        if self.stopped {
            self.drop_socket();
            return None;
        }
        for what in self.waits.due(Moment::now()) {
            let now = now_ms();
            self.action(match what {
                Later::Reconnect => Action::Reconnect { now_ms: now },
                Later::Tick => Action::Tick { now_ms: now },
            });
        }
        if self.next_tick.is_due() {
            self.next_tick = Moment::after_ms(TICK_MS);
            self.action(Action::Tick { now_ms: now_ms() });
        }
        if self.next_ping.is_some_and(|t| t.is_due()) {
            self.next_ping = Some(Moment::after_ms(PING_MS));
            if !send_on(self.socket.as_ref(), &ClientMsg::Ping {}) {
                self.lost();
            }
        }
        // The socket a subscribe asked for opens here, after the awaits of the cycle, so the shell
        // sees the load's answer first (the order the native driver keeps).
        self.socket_housekeeping();
        let due = self
            .waits
            .earliest()
            .into_iter()
            .chain([self.next_tick])
            .chain(self.next_ping)
            .min();
        Some(due.map_or(TICK_MS, |t| t.ms_until().max(1)))
    }
}

mod loop_;
