//! The Variables panel of the Rune front end (E8.3.5): the search, the buttons that open the manage view, Import variables and Export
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
//! The text of each field lives in [`PanelUi`], the part of the view state the host keeps (the shell's `TextEdit` of the kit's `Field`): the
//! host calls [`PanelUi::sync`] with the app state after every change of the app layer, so a value that changed elsewhere (another actor,
//! an undo, a refused text) shows in its field, and gives the panel a [`Host`] that says where the [`PanelUi`] lives in its state and how
//! an [`Out`] is sent. The wiring into the editor root is a later slice (the editor layout, E8.3.3, is not in this stack).
//!
//! Keys are made from ids (`keys`): the id of a collection, of a variable, and of a mode for the value field, never a place in the list.
//! What that holds, in the headless Rune runtime on Linux (`tests/list.rs`): a variable added above the row being edited moves the row
//! and leaves the focus and the text typed in it on the same field. The list scrolls (its height is the table's `variables-list`), so a
//! row below the fold is reached with the keyboard.
//!
//! # Where it differs from the web copy
//!
//! - The search field has no `Search` prefix inside the box: its label is the placeholder and its accessible name.
//! - A value that is an alias is shown as an arrow and the name of its target in the same field; the web draws the field with
//!   a bound look, which the kit's `Field` has no state for.
//! - A colour whose text is not one the swatch can draw (`controls::drawable`) shows no swatch, as the web's.
//! - The bind buttons are always shown under the row of a variable when a node is selected; the web's appear over the name on hover or
//!   focus. They are the kit's small toggle buttons.
//! - How many times a variable is used is the accessible description of its row (`used 2`, `unused`), where the web has a tooltip.

mod binds;
mod field;
mod list;
mod look;
mod modes;
mod panel;
mod row;
mod ui;
mod words;

#[doc(hidden)]
pub mod keys;

pub use panel::{View, variables_panel};
pub use ui::{Host, Out, PanelUi};
pub use words::*;
