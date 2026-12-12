//! The shell of the native desktop app (E8.2.2). It owns what a front end owns: one [`App`], the network half that carries
//! out the app's effects (`meldframe-net`), and the cached shape of the canvas. It holds no editor rule (U2): a click, a
//! button and the state it shows are the app layer's, sent as actions and read back from `AppState`.
//!
//! The server is reached by [`State::connect`] (or [`State::from_environment`]: the address, file, actor and token come from
//! the environment and the git-ignored `.dev-token`, never from an argument). The network thread loads the file and Rune's
//! `setup` and `poll` hooks hand its answers to the app layer as actions, so the window opens at once on an empty file and
//! the status says what is going on. A state made with [`State::with_nodes`] has no network: the app's effects wait in
//! [`State::outbox`], which the headless tests read.
//!
//! The same shell builds for the browser (`apps/web-rune`, E8.4.1): the network half (`meldframe-net`, blocking sockets and
//! threads) is native only, so for `wasm32` it is left out. A state made with [`State::standalone`] has the scene it was given
//! and the notice that it has no server (the scene page); one made with `State::connect_web` (`link_web.rs`, E8.4.2) starts the
//! browser half, `meldframe-net-web`, over `fetch` and the browser's WebSocket. The view, the state and the tree dump are the
//! same code.
//!
//! What is not done: no window was opened on macOS, the token is not in the system keychain, and a file that diverged from the
//! server's events halts the app and is not loaded again.

mod access;
mod activity;
pub mod editor;
mod export;
mod feedback;
#[cfg(not(target_arch = "wasm32"))]
pub mod flight;
#[cfg(not(target_arch = "wasm32"))]
pub mod headless;
mod images;
mod incoming;
pub mod keys;
#[cfg(not(target_arch = "wasm32"))]
mod link;
#[cfg(target_arch = "wasm32")]
mod link_web;
mod overlay;
mod panels;
mod state;
pub mod tree;
mod window;

pub use editor::{EDITOR_WINDOW_SIZE, entry_spec};
pub use export::ExportIo;
#[doc(hidden)]
pub use feedback::ADD_FRAME as ADD_FRAME_ENTRY;
pub use incoming::Incoming;
#[cfg(target_arch = "wasm32")]
pub use link_web::{post, selected_nodes};
pub use state::{Notice, State};
pub use window::{WINDOW_SIZE, spec, view};
pub(crate) use window::{canvas, spec_with};
