//! The state machine of the app layer: the [`App`] that owns the state and the replica, and the actions it handles.

pub(crate) mod document;
mod machine;
mod manage;
mod manage_ui;
mod panel;
mod picker;
mod variables;
mod variables_io;

pub use machine::App;
