//! The network half of the native shell, which connects to a development server and hands its answers to the app layer.
//!
//! The network half of the native shell: connecting to a development server, starting its threads and handing what they bring to
//! the app layer. It is native only (`meldframe-net` uses blocking sockets and threads); the browser's counterpart is
//! `link_web.rs`, over `meldframe-net-web`.

use crate::feedback::Restart;
use crate::{Notice, State};
use meldframe_app::{App, Effect};
use meldframe_net::{Config, Net, Output, Waker};

/// A number no earlier run of this client used for the same actor: the app's keys and node ids start with it.
fn session() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u32(std::process::id());
    h.finish() & 0xFFFF_FFFF
}

impl State {
    /// An empty file that the network half fills once the window has started (`setup`): it loads the file named in `config`
    /// and the app layer takes it as a reload.
    pub fn connect(config: Config) -> State {
        let app = App::new(&config.actor, "desktop", session(), Vec::new(), 0)
            .expect("an empty file loads");
        State {
            file: Some(config.file.clone()),
            actor: config.actor.clone(),
            config: Some(config),
            ..State::of(app)
        }
    }

    /// The server of the environment (`MELDFRAME_SERVER`, `MELDFRAME_FILE`, `MELDFRAME_ACTOR`, and the token of
    /// `MELDFRAME_TOKEN` or `.dev-token`), or an offline window that says why there is none.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_environment() -> State {
        match Config::from_process() {
            Ok(config) => State::connect(config),
            Err(e) => State {
                notice: Some(Notice::Config(e)),
                ..State::offline()
            },
        }
    }

    /// Hand the effects of the app to the network half, or keep them when there is none.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn carry(&mut self, effects: Vec<Effect>) {
        match &mut self.net {
            Some(net) => net.sync(effects, &self.app.state().connection),
            None => self.outbox.extend(effects),
        }
    }

    /// Start the network half. Rune calls this once, with the waker the network threads use to ask for a frame.
    pub(crate) fn start(&mut self, wake: Waker) {
        // The decoders of the images ask for a frame the same way the network threads do.
        self.images.set_waker(wake.clone());
        if let Some(config) = self.config.take() {
            self.restart = Some(Restart {
                config: config.clone(),
                wake: wake.clone(),
            });
            self.net = Some(Net::start(config, wake));
        }
    }

    /// Load the file again: the network half is dropped and started anew on a fresh app, which takes the file as its first reload.
    /// What a halted app holds (the drafts, the queued changes, the history) goes with it. A state with no network half has nothing
    /// to start, and nothing happens.
    pub(crate) fn reload(&mut self) {
        let Some(Restart { config, wake }) = self.restart.clone() else {
            return;
        };
        self.net = None;
        let app = App::new(&config.actor, "desktop", session(), Vec::new(), 0)
            .expect("an empty file loads");
        self.renew(app);
        self.net = Some(Net::start(config, wake));
    }

    /// Take what the network half has and give it to the app layer. True when something the view shows changed: an event of
    /// the app, or the notice. The tick every second is not one.
    pub(crate) fn drain(&mut self) -> bool {
        let Some(net) = &self.net else { return false };
        let outputs = net.poll();
        let mut changed = false;
        let mut actions = Vec::new();
        for output in outputs {
            match output {
                Output::Action(action) => actions.push(action),
                Output::Asset { id, fetched } => changed |= self.asset_arrived(&id, fetched),
                Output::Problem(problem) => {
                    let notice = problem.map(Notice::Net);
                    changed |= notice != self.notice;
                    self.notice = notice;
                }
            }
        }
        // One burst: the panels' fields are brought in step once, after the last of its actions.
        changed |= self.apply_all(actions);
        changed
    }
}
