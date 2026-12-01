//! The Activity panel of the Rune front end (E8.3.6): one lane for each actor with its batches newest first, then the checkpoints. It is
//! the Rune copy of `packages/web-activity` and draws what `AppState` says (`activity`, `checkpoints`, `checkpoints_status`,
//! `can_create_checkpoint`, `confirm`) and sends [`Out`]: an `Action` for the app layer, or the opening or folding of a lane, which is
//! the panel's own view state ([`PanelUi`], held by the host, as the web panel holds it in the component).
//!
//! The crate holds no state of the product and no rule (U2). The lanes, their order, the counts, which row may be reverted and the
//! question being asked are the app layer's; the notes, the actors and the node names of a summary were made safe once where they
//! enter the app layer (rule U9: the note by `Note::clean` of `meldframe-activity`, which cuts hidden characters and controls, the
//! marks past a run, the line breaks past three and the length past 500 characters, where `Note::parse` would refuse; the node names
//! by `meldframe_text::label` in the summary of a row; the actor by the strict profile, which drops a header whose actor holds a
//! hidden character), so nothing here cleans a text and a row is drawn from the rows alone. `tests/app.rs` feeds a note, actors and node
//! names with U+202E and U+200B through the real app layer and asks the trees for them.
//!
//! Known limit: the keys of the lanes, batches and checkpoints are their places (`lane-head-{i}`, `revert-{lane}-{batch}`,
//! `restore-{i}`). A new batch that moves a lane or a row while the question is open leaves the question as it is (the app layer holds
//! it, by actor and prefix or by checkpoint id), but the focus that went to Cancel is not given back to the control that opened it: it
//! is given back to nothing (`tests/question.rs`, `a_question_stays_while_the_lanes_move_but_the_focus_is_not_given_back`). Keys by
//! actor and prefix (and checkpoint id) on the lane, the row and the two buttons give it back; that was tried and not kept, because it
//! renames every key the tests and the goldens use. A lane the person never opened or folded is open only while it is first, so a new
//! lane above it folds it.
//!
//! The question before a Revert or a Restore is the kit's Dialog, put in the layer the host mounts over the page (`controls::mount`).

mod batch;
mod checkpoints;
mod dialog;
mod lane;
mod message;
mod panel;
mod ui;
mod words;

pub use batch::Send;
pub use message::*;
pub use panel::{Props, panel, tab_badge, tab_badge_label};
pub use ui::{Out, PanelUi};
pub use words::*;
