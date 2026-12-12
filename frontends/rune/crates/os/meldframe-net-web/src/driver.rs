//! The half that carries out the effects of the app layer in the browser (E8.4.2). It is the native
//! driver (`meldframe_net::driver`) read again for `fetch` and `WebSocket`: it loads the file, keeps
//! the live socket, sends the ops of every `SendOps` effect one after the other, runs the timers and
//! hands what happens back as actions and problems. It keeps no editor rule: when to reconnect, how
//! long to back off, what to send again and which frame means what are the app layer's, and this
//! half only does what an effect asks and says what happened as an action.
//!
//! The loop of a shell around it is the native one:
//!
//! 1. `WebNet::start(config, wake)`: the first cycle loads the file; the first outputs are
//!    `Action::Reload` and `Action::Attribute`.
//! 2. After each `App::dispatch`, `net.sync(effects, &app.state().connection)`.
//! 3. When `wake` fires, `net.poll()` and dispatch each `Output::Action`; an `Output::Problem` is
//!    for the status line.
//!
//! The machinery behind it is the browser's, and the state and the loop live in the `machine`
//! module.

use crate::config::WebConfig;
use meldframe_app_model::Effect;
use meldframe_app_model::state::Connection;
#[cfg(target_arch = "wasm32")]
use std::sync::atomic::{AtomicU64, Ordering};

/// The generation of the next half: a `WebNet` started while another is still finishing never
/// reads the other's machine.
#[cfg(target_arch = "wasm32")]
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The running network half. Dropping it tells the loop to close the socket and end; the browser
/// has no thread to stop.
#[derive(Debug)]
pub struct WebNet {
    /// Which half this is: the key to its machine (wasm).
    #[cfg(target_arch = "wasm32")]
    gen_id: u64,
    /// The connection state of the last `sync`, so a call that changes nothing sends nothing.
    last: Option<Connection>,
}

impl WebNet {
    /// Start loading the file and carrying out effects. `wake` is called each time an output is
    /// queued, from the task or from a socket closure, and asks the shell for a frame.
    pub fn start(config: WebConfig, wake: crate::Waker) -> WebNet {
        #[cfg(target_arch = "wasm32")]
        {
            let gen_id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
            crate::machine::start(gen_id, config, wake);
            WebNet { gen_id, last: None }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            // No browser, no half: the shell never starts one outside `wasm32`, and a native call
            // reads an empty poll. The type keeps its shape, so the shell code is one code.
            let _ = (config, wake);
            WebNet { last: None }
        }
    }

    /// Hand over the effects of a dispatch and the connection state after it. Nothing is sent when
    /// there is no effect and the state is the one the last call gave.
    pub fn sync(&mut self, effects: Vec<Effect>, connection: &Connection) {
        if effects.is_empty() && self.last.as_ref() == Some(connection) {
            return;
        }
        self.last = Some(*connection);
        #[cfg(target_arch = "wasm32")]
        crate::machine::queue(self.gen_id, effects, *connection);
        #[cfg(not(target_arch = "wasm32"))]
        drop(effects);
    }

    /// Ask for the bytes of the asset `id` (`GET /v1/assets/{id}`): the answer comes back as an `Output::Asset`. Each ask is a request
    /// of its own, beside the loop of the half, so the caller bounds how many are out; outside `wasm32` there is no half and nothing
    /// comes back.
    pub fn fetch_asset(&self, id: &str) {
        #[cfg(target_arch = "wasm32")]
        crate::machine::fetch_asset(self.gen_id, id.to_owned());
        #[cfg(not(target_arch = "wasm32"))]
        let _ = id;
    }

    /// Everything queued since the last call, oldest first.
    pub fn poll(&self) -> Vec<crate::Output> {
        #[cfg(target_arch = "wasm32")]
        return crate::machine::drain(self.gen_id);
        #[cfg(not(target_arch = "wasm32"))]
        Vec::new()
    }
}

impl Drop for WebNet {
    fn drop(&mut self) {
        #[cfg(target_arch = "wasm32")]
        crate::machine::stop(self.gen_id);
    }
}
