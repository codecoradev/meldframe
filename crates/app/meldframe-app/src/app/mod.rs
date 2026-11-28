//! The state machine of the app layer: the [`App`] that owns the state and the replica, and the actions it handles.

mod assets;
mod canvas;
pub(crate) mod document;
mod gesture;
mod hit;
mod interact;
mod machine;
mod manage;
mod manage_ui;
mod panel;
mod picker;
mod pointer;
mod props;
mod variables;
mod variables_io;

pub use machine::App;
