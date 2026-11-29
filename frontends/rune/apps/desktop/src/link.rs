//! The network half of the shell: what a state does with the effects of the app layer and with what the network brings back.
//! The hand-over is the same on both targets (`Net::sync` takes the effects, an `Output` comes back and is applied by
//! [`State::take`]); only how a network half starts and how its outputs arrive differ. Native: `meldframe-net` runs threads that
//! Rune's `setup` starts with a waker, and `poll` drains them. Browser: `meldframe-net-web` calls a sink from `fetch` and
//! `WebSocket` callbacks, and the sink queues each output on the app (`AppHandle::update`).

use crate::{Notice, OUTBOX_MAX, State};
use meldframe_app::Effect;
use meldframe_net_core::Output;

impl State {
    /// Hand the effects of the app to the network half, or keep them (up to [`OUTBOX_MAX`], the newest) when there is none.
    pub(crate) fn carry(&mut self, effects: Vec<Effect>) {
        match &mut self.net {
            Some(net) => net.sync(effects, &self.app.state().connection),
            None => {
                self.outbox.extend(effects);
                let over = self.outbox.len().saturating_sub(OUTBOX_MAX);
                self.outbox.drain(..over);
            }
        }
    }

    /// Give one output of the network half to the app layer or to the notice. True when something the view shows changed: an
    /// event of the app, or the notice. The tick every second is not one.
    pub(crate) fn take(&mut self, output: Output) -> bool {
        match output {
            Output::Action(action) => self.apply(action),
            Output::Problem(problem) => {
                let notice = problem.map(Notice::Net);
                let changed = notice != self.notice;
                self.notice = notice;
                changed
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use meldframe_app::App;
    use meldframe_net::{Config, Net, Waker};

    /// A number no earlier run of this client used for the same actor: the app's keys and node ids start with it.
    fn session() -> u64 {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u32(std::process::id());
        h.finish() & 0xFFFF_FFFF
    }

    impl State {
        /// An empty file that the network half fills once the window has started (`setup`): it loads the file named in
        /// `config` and the app layer takes it as a reload.
        pub fn connect(config: Config) -> State {
            let app = App::new(&config.actor, "desktop", session(), Vec::new(), 0)
                .expect("an empty file loads");
            State {
                config: Some(config),
                ..State::of(app)
            }
        }

        /// The server of the environment (`MELDFRAME_SERVER`, `MELDFRAME_FILE`, `MELDFRAME_ACTOR`, and the token of
        /// `MELDFRAME_TOKEN` or `.dev-token`), or an offline window that says why there is none.
        pub fn from_environment() -> State {
            match Config::from_process() {
                Ok(config) => State::connect(config),
                Err(e) => State {
                    notice: Some(Notice::Config(e)),
                    ..State::offline()
                },
            }
        }

        /// Start the network half. Rune calls this once, with the waker the network threads use to ask for a frame.
        pub(crate) fn start(&mut self, wake: Waker) {
            if let Some(config) = self.config.take() {
                self.net = Some(Net::start(config, wake));
            }
        }

        /// Take what the network half has and give it to the app layer.
        pub(crate) fn drain(&mut self) -> bool {
            let Some(net) = &self.net else { return false };
            let mut changed = false;
            for output in net.poll() {
                changed |= self.take(output);
            }
            changed
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use meldframe_app::App;
    use meldframe_net_web::Net;
    use rune::AppHandle;

    impl State {
        /// An empty file that the page's own server fills: `meldframe-net-web` loads `file` from the page's origin (the page's
        /// server adds the token, so nothing here holds one) and keeps the live socket. The window opens at once and the status
        /// says what is going on. `session` is a number no earlier page load used for this actor (the app's keys and node ids
        /// start with it); `handle` is how the network half queues what it brings on the app.
        pub fn connect_web(
            file: &str,
            actor: &str,
            session: u64,
            handle: AppHandle<State>,
        ) -> State {
            let app = App::new(actor, "web", session, Vec::new(), 0).expect("an empty file loads");
            let net = Net::start(file, move |output| {
                handle.update_if(move |state, _| state.take(output));
            });
            State {
                net: Some(net),
                ..State::of(app)
            }
        }
    }
}
