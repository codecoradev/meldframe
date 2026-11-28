//! The state machine of the app layer: the [`App`] that owns the state and the replica, and the actions it handles.

pub(crate) mod document;
mod machine;

pub use machine::App;
