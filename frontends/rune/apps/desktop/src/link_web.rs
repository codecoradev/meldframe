//! The network half of the browser shell (E8.4.2, slice 3): the same shape as the native [`link`]
//! (`link.rs`), over `meldframe-net-web`. The origin is the page's own, the file and the actor are
//! given by the entry of the page (`open_live`), and the credential is the one the page has, so
//! nothing here names a token. Rune's `setup` starts the half with its waker and `poll` hands what
//! it brought to the app layer, as on a desktop window.

use crate::{Notice, State};
use meldframe_app::App;
use meldframe_net_web::{Waker, WebConfig, WebNet};

/// A number no earlier run of this client used for the same actor: the app's keys and node ids
/// start with it. The browser has no process id; the run reads the clock (a page load is a run).
fn session() -> u64 {
    (meldframe_net_web::session_seed() & 0xFFFF_FFFF) | 1
}

impl State {
    /// An empty file the network half fills once the window has started (`setup`): it loads the
    /// file named in `config` and the app layer takes it as a reload.
    pub fn connect_web(config: WebConfig) -> State {
        web_sys::console::warn_1(&"NET: connect_web".into());
        let app =
            App::new(&config.actor, "web", session(), Vec::new(), 0).expect("an empty file loads");
        State {
            web_config: Some(config),
            ..State::of(app)
        }
    }

    /// Start the browser half. Rune calls this once, with the waker the half uses to ask for a
    /// frame.
    pub(crate) fn start_web(&mut self, wake: Waker) {
        web_sys::console::warn_1(&"NET: setup ran".into());
        if let Some(config) = self.web_config.take() {
            web_sys::console::warn_1(&"NET: config present".into());
            self.net = Some(WebNet::start(config, wake));
        } else {
            web_sys::console::warn_1(&"NET: config missing".into());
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
