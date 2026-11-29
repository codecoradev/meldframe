//! The network half of the Rune web app (E8.4.2). The browser has no thread to block and no socket to open: it has `fetch`
//! and `WebSocket`, and answers come as events. This crate carries out the effects of the app layer on them and hands what
//! happened back as actions, as `meldframe-net` does for the native client, with the routes, the frames and the snapshot read
//! by the same code (`meldframe-net-core`).
//!
//! Two parts:
//!
//! - [`link`] decides: the load, the socket and the cursor (the `after` of the live route is the number the app layer's own
//!   `Effect::Subscribe` names, so a reconnect continues from the last change the app confirmed), the queue of ops, the epoch
//!   that tells the request of a lost connection from a current one. It has no browser in it and is tested natively.
//! - the browser glue (wasm32 only) turns a [`Cmd`] into a `fetch`, a `WebSocket` call or a timer, and an event into a call of
//!   the link. It decides nothing.
//!
//! When to reconnect, how long to back off, what to send again and which frame means what are the app layer's. The page and
//! the server share one origin: every path is relative, so the page holds no address and no token, and the proxy of
//! `apps/web-rune/scripts/serve.mjs` adds the `Authorization` header. The socket cannot say why a handshake failed (a refused
//! token is a close with no status), so the REST load is what shows a refusal.
//!
//! Not here: a long-poll fallback for a network that blocks WebSocket (documented in `docs/epics.md` under E8.4.2 as a limit),
//! TLS (the browser does it, but the proxy is plain HTTP on loopback), a PNG for an export or an agent's capture request.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod link;

#[cfg(target_arch = "wasm32")]
pub use browser::Net;
pub use link::{Cmd, Later, Link, PROXY_FAILURE_HEADER, answer_of};
