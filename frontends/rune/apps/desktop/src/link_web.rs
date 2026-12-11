//! The network half of the browser shell, over fetch and the browser's WebSocket.
//!
//! The network half of the browser shell (E8.4.2, slice 3): the same shape as the native [`link`]
//! (`link.rs`), over `meldframe-net-web`. The origin is the page's own, the file and the actor are
//! given by the entry of the page (`open_live`), and the credential is the one the page has, so
//! nothing here names a token. Rune's `setup` starts the half with its waker and `poll` hands what
//! it brought to the app layer, as on a desktop window.

use crate::feedback::Restart;
use crate::{Incoming, Notice, State};
use meldframe_app::{AccessOp, Action, App, FilesOp};
use meldframe_net_web::{Waker, WebConfig, WebNet};
use std::cell::RefCell;
use std::collections::VecDeque;

thread_local! {
    /// What the page's own events brought, until the next poll hands it to the app layer.
    static INCOMING: RefCell<VecDeque<Incoming>> = const { RefCell::new(VecDeque::new()) };
    /// The waker of the window, to ask for a frame when something is queued (set when the half starts).
    static WAKE: RefCell<Option<Waker>> = const { RefCell::new(None) };
    /// The ids selected in the app layer as of the last action: what a paste or a drop on the page fills.
    static SELECTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Hand the shell something the page's events brought (a paste, a drop and the upload behind them). It is taken at the next poll;
/// the window is woken for it.
pub fn post(incoming: Incoming) {
    INCOMING.with(|q| q.borrow_mut().push_back(incoming));
    WAKE.with(|w| {
        if let Some(wake) = &*w.borrow() {
            wake();
        }
    });
}

/// The ids selected in the app layer, as of the last action it was given.
pub fn selected_nodes() -> Vec<String> {
    SELECTED.with(|s| s.borrow().clone())
}

/// The fresh random nonce `App::new` asks for: 64 bits from the browser's `crypto` (see
/// `meldframe_net_web::session_seed`), one for each page load.
fn session() -> u64 {
    meldframe_net_web::session_seed()
}

impl State {
    /// An empty file the network half fills once the window has started (`setup`): it loads the
    /// file named in `config` and the app layer takes it as a reload.
    pub fn connect_web(config: WebConfig) -> State {
        let app =
            App::new(&config.actor, "web", session(), Vec::new(), 0).expect("an empty file loads");
        let mut state = State {
            file: Some(config.file.clone()),
            actor: config.actor.clone(),
            files_origin: Some(config.server.clone()),
            web_config: Some(config),
            ..State::of(app)
        };
        state.mark_current();
        state
    }

    /// A page with no file: it opens on the list of the workspace's files (ADR-0029, slice 2), asked of the page's own `origin`, as the
    /// person `actor`. There is no browser half, because no file is open: the list's requests go out by themselves
    /// (`files.rs`), and Open on a row navigates the page to `?file=<id>`.
    pub fn files_web(origin: &str, actor: &str) -> State {
        let app = App::new(actor, "web", session(), Vec::new(), 0).expect("an empty file loads");
        let mut state = State {
            actor: actor.to_owned(),
            files_origin: Some(origin.to_owned()),
            ..State::of(app)
        };
        state.act(Action::Files {
            op: FilesOp::Show {},
        });
        state
    }

    /// Start the browser half. Rune calls this once, with the waker the half uses to ask for a
    /// frame.
    pub(crate) fn start_web(&mut self, wake: Waker) {
        WAKE.with(|w| *w.borrow_mut() = Some(wake.clone()));
        if let Some(config) = self.web_config.take() {
            self.restart = Some(Restart {
                config: config.clone(),
                wake: wake.clone(),
            });
            self.net = Some(WebNet::start(config, wake));
            self.check_signed_in();
        }
    }

    /// Ask the server who is signed in (`Action::Access` `CheckSession`, answered as `Wire::Access`): the access bar is drawn for a
    /// person only. A new app knows nobody, so it is asked again each time the file is loaded anew.
    fn check_signed_in(&mut self) {
        self.act(Action::Access {
            op: AccessOp::CheckSession {},
        });
    }

    /// Load the file again: the browser half is dropped and started anew on a fresh app, which takes the file as its first reload.
    /// A state with no browser half (the scene page) has nothing to start, and nothing happens.
    pub(crate) fn reload(&mut self) {
        let Some(Restart { config, wake }) = self.restart.clone() else {
            return;
        };
        self.net = None;
        let app =
            App::new(&config.actor, "web", session(), Vec::new(), 0).expect("an empty file loads");
        self.renew(app);
        self.net = Some(WebNet::start(config, wake));
        self.check_signed_in();
    }

    /// Take what the browser half has and give it to the app layer. True when something the view
    /// shows changed: an event of the app, or the notice. The tick every second is not one.
    pub(crate) fn drain_web(&mut self) -> bool {
        let mut changed = false;
        while let Some(incoming) = INCOMING.with(|q| q.borrow_mut().pop_front()) {
            changed |= self.receive(incoming);
        }
        if let Some(net) = &self.net {
            let mut actions = Vec::new();
            for output in net.poll() {
                match output {
                    meldframe_net_core::Output::Action(action) => actions.push(action),
                    meldframe_net_core::Output::Problem(problem) => {
                        let notice = problem.map(Notice::Net);
                        changed |= notice != self.notice;
                        self.notice = notice;
                    }
                }
            }
            changed |= self.apply_all(actions);
        }
        // What a paste or a drop on the page fills is what is selected now.
        let selection = &self.app.state().selection;
        SELECTED.with(|s| {
            if *s.borrow() != *selection {
                *s.borrow_mut() = selection.clone();
            }
        });
        changed
    }
}
