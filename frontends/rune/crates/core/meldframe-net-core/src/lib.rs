//! The part of a shell's network half that needs no platform (E8.4.2). The native client (`meldframe-net`, threads and blocking
//! sockets) and the browser's (`meldframe-net-web`, `fetch` and `WebSocket`) carry out the effects of the app layer on
//! different machinery but with the same routes, so what does not depend on the machinery is here, once: the paths and bodies of
//! the routes ([`paths`]), the request behind each effect that is not an op ([`routes`]), the reading of a snapshot ([`load`])
//! and of a frame of the live socket ([`frames`]), the reading of a page of changes for the polling fallback, and the connection
//! itself as a machine with no platform in it ([`link`]). It opens no socket and starts no thread, and builds for every target.

mod access;
mod frames;
pub mod link;
mod paths;
mod routes;
mod steps;

use meldframe_net_read::{changes, load, request};

pub use access::{LOGIN_PATH, access_call, login_path};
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

/// The code the server closes the live stream of a deleted file with (ADR-0029, reason `file_deleted`): the shells tell it as a
/// socket event of its own and never connect to that file again by themselves.
pub const FILE_DELETED_CLOSE: u16 = 4404;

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
}
