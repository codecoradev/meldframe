//! Validation and application of a [`meldframe_protocol::Command`] to a file's nodes.
//!
//! One implementation serves the server (native) and the client (WASM), so the same ops in the same order
//! give the same file everywhere.
//!
//! Rule: validate first, change after. A command that fails validation leaves the file untouched.

mod order;
mod run;

pub use order::{
    normalize_positions, normalize_positions_with, rebalance_commands, rebalance_positions,
};
pub use run::{
    apply_command, apply_doc, apply_planned, apply_planned_doc, invert_variables, plan_command,
    plan_doc,
};
