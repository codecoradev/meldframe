//! The Variables panel of the Rune front end (E8.3.5), and its manage view: the search, the buttons that open the manage view, Import variables and Export
//! variables, and the variables of each collection listed by type with a swatch, the name, and the value of the mode on view as a field.
//! It is the Rune copy of `packages/web-panels/src/VariablesPanel.svelte` and draws what `AppState::variables` says.
//!
//! The crate holds no business state and no rule (U2). What matches a search, the rows, their order, the headings, the cap of 200 rows,
//! the use counts and what a value comes to in its mode are the app layer's, and every text that came from a file (a name of a
//! collection, a mode, a variable) was made safe to show and capped once where it entered the app layer (rule U9: `meldframe_text::label`
//! in `variables_view`), so the panel cleans nothing. What a person does becomes an [`Out`], which the host gives to the app layer:
//!
//! - The search is sent as `Action::SetVariablesQuery` as it is typed (the kit's `Field::on_change`); the app layer trims and cuts it, and
//!   the field shows its answer once the text changed under it.
//! - A value is sent as typed, as `Action::Typed` with `TypedText::VariableValue`, when Return is pressed or the field is left, and
//!   only when it differs from what the app layer shows; the panel parses nothing. A text the app layer refuses leaves the old text in
//!   the field, and Escape puts it back too.
//! - A mode is chosen with the kit's segmented control, one for each collection that has more than one mode, as `Action::SetMode`.
//! - The buttons under a row bind its variable to a field of the one selected node: Fill for a colour, Radius and Opacity for a number
//!   (the app layer lists the fields the node takes, none for no node or several), as `Action::BindProperty`; one that is on lets it go.
//!   The bind picker of a field is the Properties panel's, not drawn here.
//! - The three buttons send `Action::Manage` with `ManageOp::Open`, `Action::OpenVariablesImport` and `Action::OpenVariablesExport`.
//!   The three dialogs are the app layer's state (`manage.open`, `variables_io`); the editor draws them in the layer above the page, so
//!   that they stay when this panel goes.
//!
//! The manage view ([`manage_dialog`]) is a dialog that the app layer opens (`ManageState::open`): the collections on the left with their counts
//! and a form that adds one, the chosen one on the right (`ManageState::shown`) with its summary, its modes (the first is the default one) and
//! a form that adds a mode (with the choice of the mode whose values it copies), and its variables with a form that adds one (with its
//! type) and a table of name, type and uses. A form sends its text as it is typed (`ManageOp::SetDraft`) and draws the check the app layer
//! makes of it: a refusal in the field once something was typed, a warning or the rule of the name under it, and Add off while the name
//! cannot be sent. Return in the field adds (`CreateCollection`, `AddMode`, `AddVariable`) and leaving it adds nothing. A search that is on
//! says that the counts are partial, and a button clears it.
//!
//! A Rename button on a collection, a mode and a variable opens a field in its place with the name as it is (`ManageOp::StartRename`; the
//! field takes the focus); Return saves (`SubmitRename`: one op and one undo step, or nothing when the text is no change) and Escape cancels
//! (`CancelRename`), read before the field sees them, and either way the focus goes back to the Rename button. A name the app layer refuses
//! stays in the field with its words and Save off. A Remove button asks (`AskRemove`) and the question (`removal_words`) says what will be
//! let go: Cancel takes the focus, Escape cancels it without closing the view, Remove or Detach goes ahead (`ConfirmRemove`, one undo step
//! for the whole detach), and the focus goes back to the button that asked.
//!
//! The text of each field lives in [`PanelUi`], the part of the view state the host keeps (the shell's `TextEdit` of the kit's `Field`): the
//! host calls [`PanelUi::sync`] with the app state after every change of the app layer, so a value that changed elsewhere (another actor,
//! an undo, a refused text) shows in its field, and gives the panel a [`Host`] that says where the [`PanelUi`] lives in its state and how
//! an [`Out`] is sent. The desktop shell's editor root does this (`meldframe-desktop`, `panels.rs`, E8.3.3), and drops
//! `Out::ChooseImportFile` until an os adapter can read a file.
//!
//! Keys are made from ids (`keys`): the id of a collection, of a variable, and of a mode for the value field, never a place in the list.
//! What that holds, in the headless Rune runtime on Linux (`tests/list.rs`): a variable added above the row being edited moves the row
//! and leaves the focus and the text typed in it on the same field. The list scrolls (its height is the table's `variables-list`), so a
//! row below the fold is reached with the keyboard.
//!
//! # Where it differs from the web copy
//!
//! - The manage view is the kit's dialog, made as wide as twice the table's `activity` width (the kit's own is 480: `Dialog::width`, added
//!   with it), and the choice of the mode a new mode copies is a segmented control, where the web has a native select.
//! - The close button of the kit's dialog is 20 by 20 points, which Rune's `Dialog` writes in its own source: under the 24 a hit area
//!   has; Escape and a press on the scrim close the dialog too. `tests/manage.rs` pins it as a known gap.
//! - The search field has no `Search` prefix inside the box: its label is the placeholder and its accessible name.
//! - A value that is an alias is shown as an arrow and the name of its target in the same field; the web draws the field with
//!   a bound look, which the kit's `Field` has no state for.
//! - A colour whose text is not one the swatch can draw (`controls::drawable`) shows no swatch, as the web's.
//! - The bind buttons are always shown under the row of a variable when a node is selected; the web's appear over the name on hover or
//!   focus. They are the kit's small toggle buttons.
//! - How many times a variable is used is the accessible description of its row (`used 2`, `unused`), where the web has a tooltip.

mod binds;
mod field;
mod fields;
mod import;
mod import_state;
mod import_words;
mod list;
mod look;
mod manage;
mod manage_detail;
mod manage_form;
mod manage_question;
mod manage_rename;
mod manage_rename_words;
mod manage_words;
mod modes;
mod panel;
mod row;
mod ui;
mod view;
mod words;

#[doc(hidden)]
pub mod keys;

pub use import::import_dialog;
pub use import_state::{FileNote, FileRead, Ticket};
pub use import_words::*;
pub use manage::manage_dialog;
pub use manage_rename_words::*;
pub use manage_words::*;
pub use panel::variables_panel;
pub use ui::{Host, Out, PanelUi};
pub use view::View;
pub use words::*;
