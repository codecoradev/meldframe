//! The browser driver of the link (wasm only): it holds what only a browser has (the `WebSocket`s, `fetch`, the timer the loop sleeps on)
//! and does what [`meldframe_net_core::link::Link`] tells it. Every decision (the load first, the order of the ops, the socket and its
//! ping, the backoff the app asks for, the polling fallback and the probe that takes the socket back) is the link's, and is tested
//! natively with a fake clock and a fake transport. Everything here runs on the one thread the browser gives the app, and no borrow
//! of the machine crosses an await: a cycle reads what it needs at once, awaits its requests, and writes the answers back through
//! short `with` calls.

use crate::Waker;
use crate::config::WebConfig;
use crate::socket::{Event, Socket};
use crate::timer::{BrowserClock, Sleeper};
use meldframe_app_model::Effect;
use meldframe_app_model::state::Connection;
use meldframe_net_core::Output;
use meldframe_net_core::link::{Link, SocketCmd};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use wasm_bindgen_futures::spawn_local;

/// The state of the half: the link and the things it is carried out on.
pub(crate) struct Machine {
    /// Which half this is (`WebNet::start` hands one out; the loop and the shell carry it).
    gen_id: u64,
    config: WebConfig,
    link: Link,
    sleeper: Rc<Sleeper>,
    /// The sockets that are open or opening, by the id the link gave them.
    sockets: HashMap<u64, Socket>,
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
    let kick = {
        let sleeper = Rc::clone(&sleeper);
        Rc::new(move || sleeper.wake_now())
    };
    let link = Link::new(
        config.file.clone(),
        Rc::new(BrowserClock),
        wake,
        kick,
        config.fallback,
    );
    MACHINE.with(|m| {
        *m.borrow_mut() = Some(Machine {
            gen_id,
            config,
            link,
            sleeper,
            sockets: HashMap::new(),
        });
    });
    spawn_local(loop_::run(gen_id));
}

/// What the shell hands over after a dispatch: the effects and the connection state after it.
pub(crate) fn queue(gen_id: u64, effects: Vec<Effect>, connection: Connection) {
    let _ = with(gen_id, |m| m.link.queue(effects, connection));
}

/// What the half has for the shell since the last call, oldest first.
pub(crate) fn drain(gen_id: u64) -> Vec<Output> {
    with(gen_id, |m| m.link.drain()).unwrap_or_default()
}

/// Ask for the bytes of the asset `id`: one request of its own on the page's task queue, beside the loop of the link, whose answer is an
/// `Output::Asset` for the shell. A half that is gone by then takes nothing.
pub(crate) fn fetch_asset(gen_id: u64, id: String) {
    let Some(config) = with(gen_id, |m| m.config.clone()) else {
        return;
    };
    spawn_local(async move {
        let fetched = crate::asset::fetch(&config, &id).await;
        let _ = with(gen_id, |m| m.link.asset(id, fetched));
    });
}

/// The shell dropped the half: the loop closes the socket and ends.
pub(crate) fn stop(gen_id: u64) {
    let _ = with(gen_id, |m| m.link.stop());
}

/// Do what the link said to do to the sockets, in order: open, write, close. A socket the browser would not make is told to the link
/// as refused; a write the socket could not take as a failure.
pub(super) fn do_socket_cmds(gen_id: u64) {
    let Some(cmds) = with(gen_id, |m| m.link.take_socket_cmds()) else {
        return;
    };
    for cmd in cmds {
        match cmd {
            SocketCmd::Open { id, after } => open(gen_id, id, after),
            SocketCmd::Send { id, text } => {
                let _ = with(gen_id, |m| {
                    let sent = m.sockets.get(&id).is_some_and(|s| s.send(text));
                    if !sent {
                        m.link.socket_event(id, Event::Failed);
                    }
                });
            }
            SocketCmd::Close { id } => {
                let _ = with(gen_id, |m| {
                    if let Some(socket) = m.sockets.remove(&id) {
                        socket.close();
                    }
                });
            }
        }
    }
}

fn open(gen_id: u64, id: u64, after: u64) {
    // The event is read at the link's next cycle, which this wakes; a half that is gone takes nothing.
    let tell = Arc::new(move |event: Event| {
        let _ = with(gen_id, |m| m.link.socket_event(id, event));
    });
    let _ = with(gen_id, |m| match Socket::open(&m.config, after, tell) {
        Some(socket) => {
            m.sockets.insert(id, socket);
        }
        // The browser refused to make the socket (its constructor threw): the link tells the app, which backs off and tries again.
        None => m.link.socket_event(id, Event::Refused),
    });
}

mod loop_;
