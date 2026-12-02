//! The Layers panel of the Rune front end (E8.3.3): the rows the app layer built (`AppState::layers`), drawn as a list. It is the
//! Rune copy of `packages/web-panels/src/LayersPanel.svelte`. A row has the disclosure of a node with children, the marker of its
//! kind, its name, and, when another actor made the last change, that actor's name and the dot of its tone. A selected row is
//! filled and its button is the selected item of the list; a file with no node says "Nothing here yet."
//!
//! The crate holds no state and no rule (U2). Every text on a row is the app layer's, made safe to show once where it enters
//! (rule U9: the name by `meldframe_text::label`, the actor by the strict profile, and the tone by the one rule of
//! `meldframe-activity`), so nothing here cleans, hashes or reads a name from the file: a row is drawn from `LayerRow` alone, and the
//! test that proves it hands the app layer the hostile names of `hostile-names-e2e.mjs`. A press is an [`Action`]: `Select` (Shift:
//! `ToggleSelect`) on a row and `ToggleCollapsed` on its disclosure.
//!
//! # Waits for the kit, and for the model
//!
//! - Rename: the field. The app layer takes `SetProperty` with `Property::Name`; a text field is a kit control that
//!   `meldframe-ui-rune` does not have yet (E8.3.4 adds the typed text path), so a row cannot be renamed here.
//! - Reorder: `Action::Reorder` exists in the app layer; the gesture (a drag of a row, or a menu) needs the kit's menu, or a
//!   drag that the pointer machine of the panel would own. Not built, and neither copy of the web panel has one today.
//! - Visibility: a node has no `visible` field (ADR-0025 is proposed, not accepted: `Node` and `NodePatch` have none, so the app
//!   layer has no row flag and no action), so there is nothing to draw or send. When it lands the eye is a kit button or switch on
//!   the row, drawn from `LayerRow`, and the room rule of the ADR (a hidden node keeps its room) is the layout core's.
//! - The disclosure is a text glyph (`>` and `v`) and the markers are shapes of the token table: the icon set of the kit does not
//!   exist yet.
//! - Rows are all built on every frame the panel changes: `El::virtual_rows` needs the rows to be reachable from the host's state,
//!   which this generic panel does not have. A file of thousands of nodes needs that, and the budget of C4 has not been measured
//!   for this panel.

mod marker;
mod row;

pub use row::{NO_NAME, Send, shown_name};

use meldframe_app::Action;
use meldframe_app_model::LayerRow;
use meldframe_ui_rune::bound::{Colour, Theme, colour, label, label_strong, space};
use rune::{El, col, text};
use std::rc::Rc;

/// The panel: a title and the tree of rows. `own` is the actor of this window (its own changes carry no label), `send` hands the
/// host an action.
pub fn layers_panel<S: 'static>(
    theme: Theme,
    rows: &[LayerRow],
    own: &str,
    send: impl Fn(&mut S, Action) + 'static,
) -> El {
    let send: Send<S> = Rc::new(send);
    let title = text("Layers")
        .key("layers-title")
        .role("heading")
        .font(label_strong())
        .color(colour(theme, Colour::TextStrong))
        .py(space::S2);
    let list = rows.iter().fold(
        col()
            .key("layer-list")
            .role("list")
            .label("Layers")
            .w_full()
            .gap(1.0),
        |list, r| list.child(row::tree_row(theme, r, own, &send)),
    );
    let panel = col()
        .key("layers")
        // A selection, a fold and a row that comes or goes land on the frame the state changed in: no spring to wait for.
        .instant_changes()
        .w_full()
        .px(space::S3)
        .pb(space::S3)
        .child(title)
        .child(list);
    if rows.is_empty() {
        panel.child(
            text("Nothing here yet.")
                .key("layers-empty")
                .font(label())
                .color(colour(theme, Colour::TextMuted))
                .py(space::S2),
        )
    } else {
        panel
    }
}
