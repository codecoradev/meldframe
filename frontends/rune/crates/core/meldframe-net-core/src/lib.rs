//! The part of a shell's network half that needs no platform (E8.4.2). The native client (`meldframe-net`, threads and blocking
//! sockets) and the browser's (`meldframe-net-web`, `fetch` and `WebSocket`) carry out the effects of the app layer on
//! different machinery but with the same routes, so what does not depend on the machinery is here, once: the paths and bodies of
//! the routes ([`paths`]), the request behind each effect that is not an op ([`routes`]), the route of an image's bytes ([`asset_path`], [`of_asset_answer`]), the reading of a snapshot ([`load`])
//! and of a frame of the live socket ([`frames`]), the reading of a page of changes for the polling fallback, and the connection
//! itself as a machine with no platform in it ([`link`]). It opens no socket and starts no thread, and builds for every target.

mod access;
mod asset;
mod changes;
mod frames;
pub mod link;
mod load;
mod paths;
mod request;
mod routes;
mod steps;

pub use access::{LOGIN_PATH, access_call, login_path};
pub use asset::{EMPTY, Fetched, NOT_FOUND, TOO_LARGE, UNAVAILABLE, asset_path, of_asset_answer};
pub use changes::{of_changes, page_actions};
pub use frames::{Heard, hear};
pub use load::{LoadOutcome, Loaded, Problem, of_answer, of_load};
pub use paths::{
    TOOL, UPLOAD_CONTENT_TYPE, changes_path, live_path, op_body, ops_path, segment, snapshot_path,
    upload_path,
};
pub use request::{Answer, Method, NoAnswer};
pub use routes::{Call, call};
pub use steps::{TextSocket, Waits, resubscribe, send_on};

use meldframe_app_model::Action;

/// How often the app is told the time, so it can notice a silent connection or a stuck attempt.
pub const TICK_MS: u64 = 1_000;
/// The server drops a client it has not heard from within 45 s; a JSON ping keeps a quiet one alive.
pub const PING_MS: u64 = 15_000;

/// What a network half has for the shell.
#[derive(Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "short-lived values; boxing would leak into every consumer pattern"
)]
pub enum Output {
    /// An action to dispatch to the app layer.
    Action(Action),
    /// What is wrong with reaching the server, or `None` once the server answered again. Words for it are the shell's.
    Problem(Option<Problem>),
    /// What the request for the bytes of one image came to (the canvas asked for it; a shell that has no host to decode images drops
    /// it). Not an action: the app layer has no rule about an image's bytes.
    Asset { id: String, fetched: Fetched },
}
