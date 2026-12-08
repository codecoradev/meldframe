//! The Properties panel of the Rune front end (E8.3.4): the values of the one selected node, in the sections of the Design side
//! of the right card. It is the Rune copy of `packages/web-panels/src/PropertiesPanel.svelte` and its sections.
//!
//! The panel holds no business state and no rule (U2). What it draws is `AppState::properties` (`Properties`, with the
//! `sections` the node has, the `notes` of settings that have no effect where the node is, and `position_locked`), and every
//! text in it that came from a file is the app layer's, made safe to show and capped once where it entered (rule U9): the panel
//! writes no second helper for it. What a person does becomes an [`Action`](meldframe_app_model::Action):
//!
//! - A number or a text typed in a field is sent as `Action::Typed` and nothing else: the app layer parses it, holds it to the
//!   range of the field and decides that nothing changes (an empty text, the value the field has, a position the layout
//!   decides), so this crate parses no number.
//! - A choice of a segmented control or a switch is `Action::SetProperty`, and sends nothing when it is the value the node has.
//!
//! The text of a field lives in [`PanelUi`], the part of the view state the host keeps for the panel (the shell's `TextEdit` of
//! the kit's `Field`): the host calls [`PanelUi::sync`] with `AppState::properties` after every change of the app layer, so a
//! value that changed elsewhere (another actor, an undo, a refused text) shows in the field, and gives the panel a [`Host`] that
//! says where the [`PanelUi`] lives in its state and how an action is sent. The desktop shell's editor root does this
//! (`meldframe-desktop`, `panels.rs`, E8.3.3).
//!
//! # Where it differs from the web copy
//!
//! - A field has its label above it (the kit's `Field`), where the web's has a short prefix and a unit inside the box, and the
//!   numbers are in the face of the text, not the mono one.
//! - The two checkboxes of the web (Clip content, Absolute position) are the kit's switch, the only on-off control it has.
//! - The segmented control is built here from the tokens (the kit has none); it is a radio group, as the web's is.
//!
//! # Where it does as the web copy does
//!
//! - A segmented control chooses as the arrow keys move: arrowing across Linear and Radial sends one `SetProperty` each (an undo step
//!   each), and arrowing onto Image sends `OpenAssets`, after which the focus goes to the first tile once the list is there and so
//!   leaves the radio group. A value the control does not list shows no segment chosen.

mod appearance;
mod bind;
mod border;
mod cell;
mod chip;
mod ctx;
mod fill;
mod frame;
mod grid;
mod image;
mod layout;
mod panel;
mod placement;
mod section;
mod segmented;
mod shadow;
mod swatch;
mod text;
mod ui;
mod words;

pub use panel::{View, properties_panel};
pub use text::WEIGHT_MENU;
pub use ui::{Host, PanelUi};
