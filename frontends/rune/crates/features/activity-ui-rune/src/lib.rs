//! The Activity panel of the Rune front end (E8.3.6): one lane for each actor with its batches newest first, then the checkpoints. It is
//! the Rune copy of `packages/web-activity` and draws what `AppState` says (`activity`, `checkpoints`, `checkpoints_status`,
//! `can_create_checkpoint`, `confirm`) and sends [`Out`]: an `Action` for the app layer, or the opening or folding of a lane, which is
//! the panel's own view state ([`PanelUi`], held by the host, as the web panel holds it in the component).
//!
//! The crate holds no state of the product and no rule (U2). The lanes, their order, the counts, which row may be reverted and the
//! question being asked are the app layer's; the notes, the actors and the node names of a summary were made safe once where they
//! enter the app layer (rule U9: the note by `meldframe-activity`'s `Note`, which refuses a hidden character, and the actor by the
//! strict profile), so nothing here cleans a text and a row is drawn from the rows alone.
//!
//! This first branch holds the words and the panel's view state; the drawing comes in the next ones.

mod ui;
mod words;

pub use ui::{Out, PanelUi};
pub use words::*;
