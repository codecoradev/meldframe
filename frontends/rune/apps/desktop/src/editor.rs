//! The editor root: the window drawn as the editor layout, with the canvas under the cards.
//!
//! The editor root (E8.3.3): the window as the editor layout draws it, the canvas under the cards, the tool bar and the status
//! strip, instead of the bar of Move and Undo. It is a second root beside [`crate::view`] and nothing uses it by default: the
//! desktop binary and the browser build still open the bar, so the canvas tests, the web smoke and the size budget are those of
//! the bar. [`Root::Editor`] is what `meldframe-snap` opens with `"root": "editor"` in a state file, and what the shells adopt
//! in the next slice. The layout is `editor-layout-rune`, the Layers panel is `layers-ui-rune`; this file composes them with the
//! canvas and the other panels (a `ui` crate imports no feature crate, so the composition is the shell's) and words the
//! connection.

use crate::state::{connection_words, status_words};
use crate::{State, spec_with};
use editor_layout_rune::{Info, Parts, editor};
use layers_ui_rune::layers_panel;
use meldframe_text::{MAX_LABEL, label};
use meldframe_ui_rune::bound::Theme;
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
pub fn view(state: &State, _: &mut Cx<State>) -> El {
    let canvas = canvas_ui_rune::view(&state.app, &state.shape, |s: &mut State, actions| {
        for action in actions {
            s.act(action);
        }
    });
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
    editor(
        state.app.state(),
        Info {
            theme: Theme::Dark,
            file_name: &file,
            connection: &connection,
        },
        Parts {
            canvas,
            layers: layers_panel(
                Theme::Dark,
                &state.app.state().layers,
                state.actor(),
                |s: &mut State, action| s.act(action),
            ),
            design: el().key("design-panel"),
            activity: el().key("activity-panel"),
        },
        |s: &mut State, action| s.act(action),
    )
}

/// The app spec of a root.
pub fn spec(root: Root, init: fn() -> State) -> AppSpec<State> {
    match root {
        Root::Bar => crate::spec(init),
        Root::Editor => spec_with(init, view),
    }
}
