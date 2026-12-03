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
//! # The rows in view
//!
//! The list is a toolkit virtual list (`El::virtual_rows`): only the rows in the scroll viewport and a margin of it are built and
//! laid out, so the tree, and the cost of a frame, are the window's and not the file's (E8.3.3: 78 elements and 103 ms against 25,084
//! and 624 ms at 5,000 nodes). The rule of which rows are in view, the clamp of the offset when the file shrinks and the scroll to a
//! row by its key are the toolkit's, and the app layer has no scroll offset to own; what the panel adds is the one rule of
//! [`Follow`]: the row of a node selected elsewhere is revealed. Rows that are not drawn are in no accessibility tree: the
//! native one says how long the list is and where each drawn row sits (set size and position), and the web mirror of the pinned Rune
//! does not (it writes `aria-setsize` and `aria-posinset` only for an item with a control role, and a row is a list item), a gap that
//! `a11y-editor.mjs` asserts. A focused row that the wheel scrolls out of the window loses the focus (the toolkit keeps a focused text
//! field built and nothing for a focused button; `tests/window.rs` pins it).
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

mod follow;
mod marker;
mod row;

pub use follow::{Follow, row_key};
pub use row::{NO_NAME, Send, shown_name};

use meldframe_app::Action;
use meldframe_app_model::LayerRow;
use meldframe_ui_rune::bound::{Colour, Theme, colour, label, label_strong, size, space};
use rune::{El, GrowthSpec, col, text};
use std::borrow::Cow;
use std::rc::Rc;

/// The height a row is taken to have before it is measured: every row is this high (the list adds the gap between rows to it), so the
/// length of the list is right before its rows are drawn once, and a scroll bar and a jump to a row far away are right with it.
const ROW_HEIGHT: f32 = size::CONTROL_MD;

/// How far the list keeps rows drawn beyond the viewport, and how near the viewport may come to the end of them before the window moves,
/// both in viewports (the toolkit's defaults are 2 and 1.75).
const OVERSCAN: f32 = 0.5;
const OVERSCAN_EDGE: f32 = 0.25;

/// The space the list leaves between two rows.
const ROW_GAP: f32 = 1.0;

/// The panel: a title and the list of rows. `rows` reads the rows of the app layer from the host's state and `own` the actor of this
/// window (its own changes carry no label); the list draws the ones in view, asking for them when the toolkit lays it out, so both
/// are read from the state and not copied. `send` hands the host an action. The panel goes in a scroll viewport, as the card body of the
/// editor layout is.
pub fn layers_panel<S: 'static>(
    theme: Theme,
    state: &S,
    rows: fn(&S) -> &[LayerRow],
    own: fn(&S) -> &str,
    send: impl Fn(&mut S, Action) + 'static,
) -> El {
    let send: Send<S> = Rc::new(send);
    let count = rows(state).len();
    let title = text("Layers")
        .key("layers-title")
        .role("heading")
        .font(label_strong())
        .color(colour(theme, Colour::TextStrong))
        .py(space::S2);
    let list = col()
        .key("layer-list")
        .role("list")
        .label("Layers")
        .w_full()
        .gap(ROW_GAP)
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            ROW_HEIGHT,
            move |s: &S, i| match rows(s).get(i) {
                Some(r) => Cow::Owned(row_key(&r.id)),
                None => Cow::Owned(format!("layer-gone-{i}")),
            },
            move |s: &S, i| match rows(s).get(i) {
                Some(r) => row::tree_row(theme, r, own(s), &send),
                None => rune::el(),
            },
        )
        .virtual_overscan(OVERSCAN, OVERSCAN_EDGE);
    let panel = col()
        .key("layers")
        // A selection, a fold and a row that comes or goes land on the frame the state changed in: no spring to wait for.
        .instant_changes()
        .w_full()
        .px(space::S3)
        .pb(space::S3)
        .child(title)
        .child(list);
    if count == 0 {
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
