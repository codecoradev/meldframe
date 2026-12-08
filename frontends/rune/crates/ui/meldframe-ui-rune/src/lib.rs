//! The controls the Rune views share, drawn from the tokens (U4); the crate holds no state of the product and no rule (U2).
//!
//! A control is given its label, whether it can be used and what a press or a commit does. Every colour, size, stroke, type style
//! and duration is read from [`bound`], the one place that turns a token of the table of `meldframe-ui` into a Rune value; Rune's own theme and scales (`rune::tok`) are not read anywhere under `frontends/rune`
//! (`tests/one_place.rs` scans for them).

pub mod bar;
pub mod bound;
pub mod controls;
pub mod drafts;
#[cfg(not(target_arch = "wasm32"))]
pub mod gallery;
pub mod icons;
pub mod words;

pub use bar::{
    BAR_HEIGHT, BUTTON_HEIGHT, BUTTON_WIDTH, STATUS_WIDTH, THEME, button, colour, status_line,
};
