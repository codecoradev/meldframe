//! The state machine of the app layer: the [`App`] that owns the state and the replica, and the actions it handles.

mod activity;
mod assets;
mod canvas;
mod checkpoints;
mod confirm_ui;
pub(crate) mod document;
mod export;
mod frames;
mod gesture;
mod hit;
mod interact;
mod link;
mod machine;
mod manage;
mod manage_ui;
mod panel;
mod picker;
mod pointer;
mod props;
mod raster;
mod retry;
mod review;
mod variables;
mod variables_io;

pub use machine::App;
