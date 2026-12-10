//! The state machine of the app layer: the [`App`] that owns the state and the replica, and the actions it handles.

mod access;
mod activity;
mod assets;
mod camera;
mod canvas;
mod checkpoints;
mod confirm_ui;
pub(crate) mod document;
mod export;
mod files;
mod frames;
mod gesture;
mod hit;
mod interact;
mod keys;
mod layers;
mod link;
mod machine;
mod manage;
mod manage_ui;
mod overlay;
pub(crate) mod palette;
mod panel;
mod picker;
mod pointer;
mod props;
mod raster;
mod retry;
mod review;
mod scene;
mod text_edit;
mod variables;
mod variables_io;
mod view;

pub use machine::App;
