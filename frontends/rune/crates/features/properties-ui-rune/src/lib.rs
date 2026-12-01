//! The Properties panel of the Rune front end (E8.3.4): the values of the one selected node, in the sections of the Design side
//! of the right card. It is the Rune copy of `packages/web-panels/src/PropertiesPanel.svelte` and its sections.
//!
//! The panel holds no business state and no rule (U2). It draws `AppState::properties`, whose text that came from a file is the app
//! layer's, made safe to show and capped once where it entered (rule U9): there is no second helper for it here. A number or a text
//! typed in a field is sent as `Action::Typed` and nothing else: the app layer parses it, holds it to the range of the field and decides
//! that nothing changes, so this crate parses no number.
//!
//! The text of a field lives in [`PanelUi`], the part of the view state the host keeps for the panel (the shell's `TextEdit` of the
//! kit's `Field`): the host gives the panel a [`Host`] (where the [`PanelUi`] is in its state and how an action is sent) and calls
//! [`PanelUi::sync`] with `AppState::properties` after every change of the app layer, so a value that changed elsewhere shows in the
//! field. The wiring into the editor root, which takes the panel as a part, is a later slice.
//!
//! Where it differs from the web copy: a field has its label above it (the kit's `Field`) where the web's has a prefix and a unit
//! inside the box, and numbers are in the face of the text, not the mono one.

mod ctx;
mod frame;
mod panel;
mod section;
mod ui;
mod words;

pub use panel::{View, properties_panel};
pub use ui::{Host, PanelUi};
