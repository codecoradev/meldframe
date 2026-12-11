//! The network half of a browser shell (E8.4.2). A shell owns a window and a socket; this crate is
//! the socket, in the browser: it loads the file with `fetch`, keeps the live `WebSocket`
//! (`web_sys`), carries out the effects of the app layer and hands back what happened as actions.
//! The routes, the reading of a snapshot and of a live frame are [`meldframe_net_core`]'s, the ones
//! the native client (`meldframe-net`) reads, so both halves answer the app layer with the same
//! actions for the same answer of the server.
//!
//! The loop of a shell around it is the native one:
//!
//! 1. `WebNet::start(config, wake)`: the first task loads the file; the first outputs are
//!    `Action::Reload` and `Action::Attribute`.
//! 2. After each `App::dispatch`, `net.sync(effects, &app.state().connection)`.
//! 3. When `wake` fires, `net.poll()` and dispatch each `Output::Action`; an `Output::Problem` is
//!    for the status line.
//!
//! No token is attached to anything: a browser request may carry no custom header, so the half is
//! same-origin by construction (the origin is the page's own, [`WebConfig::from_window`]) and the
//! credential is the one the page already has (a dev proxy adds the development token; a
//! same-origin server needs nothing). [`WebConfig::of`] takes an origin for a harness that has no
//! page, and the crate builds for every target: outside `wasm32` it opens nothing and reads
//! nothing, so the shell and its tests stay one code.
//!
//! The decisions of the half are [`meldframe_net_core::link::Link`]'s, a machine with no platform in it that a native test drives
//! with a fake clock and a fake transport; the browser driver (`machine`, wasm only) only holds the sockets, `fetch` and the timer.
//! That includes the polling fallback for a network that refuses the socket (`meldframe_net_core::link` has the rule and its
//! cost): [`WebConfig::fallback`].
//!
//! Not in this slice: TLS of any kind (an `https://` origin is refused: this half speaks to a development server on one machine,
//! as the native one does).

mod clock;
mod config;
mod driver;
mod files;
#[cfg(target_arch = "wasm32")]
mod fetch;
#[cfg(target_arch = "wasm32")]
mod machine;
#[cfg(any(target_arch = "wasm32", test))]
mod proxy;
#[cfg(target_arch = "wasm32")]
mod signin;
#[cfg(target_arch = "wasm32")]
mod socket;
#[cfg(target_arch = "wasm32")]
mod timer;

pub use config::{ConfigError, DEFAULT_ACTOR, DEFAULT_FILE, WebConfig};
pub use driver::WebNet;
pub use files::{carry_files, file_url, open_file, page_origin};
#[cfg(target_arch = "wasm32")]
pub use fetch::upload;
pub use meldframe_net_core::link::Fallback;
pub use meldframe_net_core::{Loaded, Method, NoAnswer, Output, Problem};
#[cfg(target_arch = "wasm32")]
pub use timer::now_ms;

/// The waker the shell hands to [`WebNet::start`]: the same shape as Rune's `Waker`, so the shell
/// passes the one its `setup` got.
#[cfg(target_arch = "wasm32")]
pub type Waker = std::sync::Arc<dyn Fn() + Send + Sync>;

/// The native shape, never started (the shell of a native window uses `meldframe-net`). Kept so
/// the shell code that names the type is one code on both targets.
#[cfg(not(target_arch = "wasm32"))]
pub type Waker = std::sync::Arc<dyn Fn() + Send + Sync>;

/// A number no earlier run of this page used, for the app layer's keys and node ids (`App::new` asks
/// for a fresh random nonce for each app an actor makes, which must never repeat). In the browser
/// it is 64 bits from `crypto.getRandomValues`; a page that has none gets the clock mixed with
/// `Math.random`, which is weaker and says so here. Outside `wasm32` it is the process time.
pub fn session_seed() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        random_u64().unwrap_or_else(|| {
            let clock = js_sys::Date::now() as u64;
            let noise = (js_sys::Math::random() * 9_007_199_254_740_992.0) as u64;
            clock.rotate_left(21) ^ noise
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
    }
}

/// Two random words of the browser's own generator, or `None` where there is no `crypto`.
#[cfg(target_arch = "wasm32")]
fn random_u64() -> Option<u64> {
    use wasm_bindgen::JsCast;
    let crypto = js_sys::Reflect::get(&js_sys::global(), &"crypto".into()).ok()?;
    let fill = js_sys::Reflect::get(&crypto, &"getRandomValues".into())
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    let words = js_sys::Uint32Array::new_with_length(2);
    fill.call1(&crypto, &words).ok()?;
    Some((u64::from(words.get_index(0)) << 32) | u64::from(words.get_index(1)))
}
