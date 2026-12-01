//! The network half of the browser shell (E8.4.2, slice 3): the same shape as the native [`link`]
//! (`link.rs`), over `meldframe-net-web`. The origin is the page's own, the file and the actor are
//! given by the entry of the page (`open_live`), and the credential is the one the page has, so
//! nothing here names a token. Rune's `setup` starts the half with its waker and `poll` hands what
//! it brought to the app layer, as on a desktop window.

use crate::{Notice, State};
use meldframe_app::App;
use meldframe_net_web::{Waker, WebConfig, WebNet};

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
        State {
            file: Some(config.file.clone()),
            actor: config.actor.clone(),
            web_config: Some(config),
            ..State::of(app)
        }
    }

    /// Start the browser half. Rune calls this once, with the waker the half uses to ask for a
    /// frame.
    pub(crate) fn start_web(&mut self, wake: Waker) {
        if let Some(config) = self.web_config.take() {
            self.net = Some(WebNet::start(config, wake));
        }
    }

    /// Take what the browser half has and give it to the app layer. True when something the view
    /// shows changed: an event of the app, or the notice. The tick every second is not one.
    pub(crate) fn drain_web(&mut self) -> bool {
        let Some(net) = &self.net else { return false };
        let mut changed = false;
        for output in net.poll() {
            match output {
                meldframe_net_core::Output::Action(action) => changed |= self.apply(action),
                meldframe_net_core::Output::Problem(problem) => {
                    let notice = problem.map(Notice::Net);
                    changed |= notice != self.notice;
                    self.notice = notice;
                }
            }
        }
        changed
    }
}
