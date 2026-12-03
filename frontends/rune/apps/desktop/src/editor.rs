//! The editor root: the window drawn as the editor layout, with the canvas under the cards.
//!
//! The editor root (E8.3.3): the window as the editor layout draws it, the canvas under the cards, the tool bar and the status
//! strip, instead of the bar of Move and Undo. It is a second root beside [`crate::view`] and nothing uses it by default: the
//! desktop binary and the browser build still open the bar, so the canvas tests, the web smoke and the size budget are those of
//! the bar. [`Root::Editor`] is what `meldframe-snap` opens with `"root": "editor"` in a state file, and what the shells adopt
//! in the next slice. The layout is `editor-layout-rune`, the Layers panel is `layers-ui-rune`; this file composes them with the
//! canvas and the other panels (a `ui` crate imports no feature crate, so the composition is the shell's) and words the
//! connection. The Design side of the right card is the Variables section, the Properties panel and the Export section (`panels`,
//! `export`), the Activity tab is the Activity panel (`activity`), and the page is rooted with `controls::mount` as the bar's is, with
//! the dialogs (the Variables section's, the Export dialog, the question of the Activity panel) and the card of the palette or the
//! shortcut sheet above it.

use crate::state::{connection_words, status_words};
use crate::{State, activity, canvas, feedback, overlay, panels, spec_with};
use activity_ui_rune::{tab_badge, tab_badge_label};
use editor_layout_rune::{Info, Parts, editor};
use layers_ui_rune::layers_panel;
use meldframe_text::{MAX_LABEL, label};
use meldframe_ui_rune::THEME;
use meldframe_ui_rune::bound::{Theme, shared_kit};
use meldframe_ui_rune::controls::mount;
use rune::{AppSpec, Cx, El, el};

/// The name a state shows for its file when it was not asked to open one.
const UNNAMED: &str = "Untitled";

/// Which root view the window draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Root {
    /// The bar of Move and Undo over the canvas: what the desktop binary and the browser build draw today.
    #[default]
    Bar,
    /// The editor layout.
    Editor,
}

/// The editor layout around the canvas of the app layer.
pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    // A file that did not open has no editor to show: the page says why, and Try again starts the load once more.
    if let Some(page) = feedback::failed(state, cx) {
        return page;
    }
    let file = match state.file() {
        Some(name) => label(name, MAX_LABEL),
        None => UNNAMED.to_owned(),
    };
    // The words of the connection are the shell's, as in the bar: a state that has a notice says it after them.
    let connection = if state.notice.is_some() {
        status_words(state)
    } else {
        connection_words(&state.app.state().connection)
    };
    // The panels leave their menus and pickers in `layer`, and the dialogs of the Variables section go there whether the card shows
    // or not; the card of the palette is the last, so it is above them. A card that is folded, or on the Activity tab, draws no body
    // for the Design side, so none is built.
    let k = shared_kit(THEME);
    let mut layer = Vec::new();
    let design = if panels::design_shown(state.app.state()) {
        panels::design(state, &k, &mut layer)
    } else {
        el().key("design-panel")
    };
    panels::dialogs(state, &k, &mut layer);
    let activity = activity::body(state, &mut layer);
    overlay::build(state, &k, &mut layer);
    let unreviewed = state.app.state().activity.unreviewed_count;
    let page = editor(
        state.app.state(),
        Info {
            theme: Theme::Dark,
            file_name: &file,
            connection: &connection,
            activity_badge: tab_badge(unreviewed),
            activity_badge_label: tab_badge_label(unreviewed),
        },
        Parts {
            // The feedback layer is a child of the canvas, as the text field is: it fills the room the cards leave, and only what it
            // draws takes the pointer.
            canvas: canvas(state).child(feedback::over_canvas(state)),
            layers: layers_panel(
                Theme::Dark,
                &state.app.state().layers,
                state.actor(),
                |s: &mut State, action| s.act(action),
            ),
            design,
            activity,
        },
        |s: &mut State, action| s.act(action),
    );
    mount(cx, &k, page, layer)
}

/// The app spec of a root.
pub fn spec(root: Root, init: fn() -> State) -> AppSpec<State> {
    match root {
        Root::Bar => crate::spec(init),
        Root::Editor => spec_with(init, view),
    }
}
