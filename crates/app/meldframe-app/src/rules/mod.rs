//! The rules of the app layer that hold a little state of their own and are given what they need: the retries of a refused op, the review record and the plans of a revert and a restore, the checkpoint list as the server sent it, the mode picks, the level of an action, the commands of a drop and of a resize on a laid-out canvas, the key table, the command palette, the canvas's way to its boxes and the PNG export of a frame.
//!
//! None of it holds an `AppState`, an event list or a replica, and nothing reads a clock or does I/O: time comes in as a
//! number. The state machine that owns the state, the replica and the events is the rest of `meldframe-app`, and calls these.
//! The tests are in the app test crates (`meldframe-app-unit-tests` and the others), which call these through `meldframe_app::rules`.

pub mod arrow;
pub mod canvas;
pub mod canvas_overlay;
pub mod checkpoints;
pub mod code;
pub mod draw;
pub mod drop;
pub mod handle;
pub mod jobs;
pub mod keys;
pub mod level;
pub mod link;
pub mod modes;
pub mod multi;
pub mod palette;
pub mod png;
pub mod raster;
pub mod resize;
pub mod retry;
pub mod review;
pub mod subscribe;
