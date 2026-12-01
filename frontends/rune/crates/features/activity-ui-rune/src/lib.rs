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
//! Keys: every key of a lane, a batch or a checkpoint is made from what it is, never from where it stands (`keys`: the actor of a lane,
//! the actor and key prefix of a batch, the id of a checkpoint). What that holds, in the headless Rune runtime on Linux (`tests/question.rs`,
//! whose focus tests fail when the keys go back to places): while a Revert question is open, a new batch at the head of its lane, or
//! another lane that comes above the lane of the batch, leaves the question on the batch it named, and Cancel or Escape gives the focus
//! back to that batch's Revert. For that to hold when the person never opened or folded a lane, asking to revert pins the lane of the
//! batch open (`PanelUi::sent`); a Restore has no lane to pin. A new checkpoint above the one asked about keeps the focus return to its
//! Restore the same way. What does not hold: a lane the person never opened, folded or asked a Revert in is open only while it is
//! first, so when another lane comes above it with no question open it folds, and the lane that a person is reading can fold under
//! them (`tests/question.rs` pins this). How a real window with a platform focus behaves is not proven. Two rows with one actor and prefix
//! (a lane that lists a prefix twice) get one key and Rune renames the later one `#dup1`, so both still draw (`tests/keys.rs`).
//!
//! Rune gives the element key to the accessibility tree as the node's author id, so these keys, which hold the actor and the prefix, reach
//! it. They are identifiers and not text or labels (the name a reader is given is the label); what a screen reader does with an author id
//! was not verified.
//!
//! The question before a Revert or a Restore is the kit's Dialog, put in the layer the host mounts over the page (`controls::mount`).

mod batch;
mod checkpoints;
mod dialog;
/// Test support: the keys the panel gives its parts, which the tests ask the tree for. Not an interface for a host.
#[doc(hidden)]
pub mod keys;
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
