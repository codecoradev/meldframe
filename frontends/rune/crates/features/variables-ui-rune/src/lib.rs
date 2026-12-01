//! The Variables panel of the Rune front end (E8.3.5): the search, the buttons that open the manage view, Import variables and Export
//! variables, and the count of the variables that match. It is the Rune copy of `packages/web-panels/src/VariablesPanel.svelte`
//! and draws what `AppState::variables` says.
//!
//! The crate holds no business state and no rule (U2). What matches a search, how many variables there are and what the panel lists are
//! the app layer's, and every text that came from a file (a name of a collection, a mode, a variable) was made safe to show and capped
//! once where it entered the app layer (rule U9: `meldframe_text::label` in `variables_view`), so the panel cleans nothing. What a
//! person does becomes an [`Out`], which the host gives to the app layer:
//!
//! - The search is sent as `Action::SetVariablesQuery` as it is typed (the kit's `Field::on_change`); the app layer trims and cuts it, and
//!   the field shows its answer once the text changed under it.
//! - The three buttons send `Action::Manage` with `ManageOp::Open`, `Action::OpenVariablesImport` and `Action::OpenVariablesExport`.
//!   The three dialogs are the app layer's state (`manage.open`, `variables_io`); the editor draws them in the layer above the page, so
//!   that they stay when this panel goes.
//!
//! The text of the search lives in [`PanelUi`], the part of the view state the host keeps (the shell's `TextEdit` of the kit's `Field`):
//! the host calls [`PanelUi::sync`] with the app state after every change of the app layer, and gives the panel a [`Host`] that says
//! where the [`PanelUi`] lives in its state and how an [`Out`] is sent. The wiring into the editor root is a later slice (the editor
//! layout, E8.3.3, is not in this stack).
//!
//! # Where it differs from the web copy
//!
//! - The search field has no `Search` prefix inside the box: its label is the placeholder and its accessible name.

mod field;
mod look;
mod panel;
mod ui;
mod words;

pub use panel::{View, variables_panel};
pub use ui::{Host, Out, PanelUi};
pub use words::*;
