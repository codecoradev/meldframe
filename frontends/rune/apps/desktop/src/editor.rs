//! The editor root: the window drawn as the editor layout, with the canvas under the cards.
//!
//! The editor root (E8.3.3): the window as the editor layout draws it, the canvas under the cards, the tool bar and the status
//! strip, instead of the bar of Move and Undo. It is the root the shells open ([`entry_spec`], the desktop binary and the browser
//! page); the bar of [`crate::view`] stays as [`Root::Bar`] for what tests the canvas, the transport and the measurements through
//! it, and `meldframe-snap` opens either, the bar for a state file that names no root and the editor with `"root": "editor"`. The
//! layout is `editor-layout-rune`, the Layers panel is `layers-ui-rune`; this file composes them with the
//! canvas and the other panels (a `ui` crate imports no feature crate, so the composition is the shell's) and words the
//! connection. The Design side of the right card is the Variables section, the Properties panel and the Export section (`panels`,
//! `export`), the Activity tab is the Activity panel (`activity`), and the page is rooted with `controls::mount` as the bar's is, with
//! the dialogs (the Variables section's, the Export dialog, the question of the Activity panel) and the card of the palette or the
//! shortcut sheet above it.

use crate::state::{connection_words, status_words};
use crate::{State, activity, canvas, feedback, files, keys, overlay, panels, spec_with};
use activity_ui_rune::{tab_badge, tab_badge_label};
use editor_layout_rune::{Hooks, Info, Parts, editor};
use layers_ui_rune::layers_panel;
use meldframe_text::{MAX_LABEL, label};
use meldframe_ui_rune::bound::shared_kit;
use meldframe_ui_rune::controls::mount;
use rune::{AppSpec, Cx, El, el};

/// The name a state shows for its file when it was not asked to open one.
const UNNAMED: &str = "Untitled";

/// The size the editor root opens at, in points: the smallest layout the editor is checked at (`docs/design-qa.md`), which the
/// cards of both sides and the canvas between them fit.
pub const EDITOR_WINDOW_SIZE: (f32, f32) = (1280.0, 800.0);

/// Which root view the window draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Root {
    /// The bar of Move and Undo over the canvas: what the canvas tests, the frame budget, the measurements and the pixel golden of
    /// the desktop draw, and what the pages of the browser scripts that test the transport ask for (`?root=bar`). Nobody gets it
    /// by default.
    Bar,
    /// The editor layout: what the desktop binary and the browser build open (E8.3.3).
    #[default]
    Editor,
}

/// What the layout asks of the shell: which menu is open, a menu row (it runs the entry of the app layer's catalogue with its id, as the
/// palette does) and the theme.
const HOOKS: Hooks<State> = Hooks {
    set_menu: |s, menu| s.menu = menu,
    run: State::run_palette,
    toggle_theme: State::toggle_theme,
};

/// The editor layout around the canvas of the app layer.
pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    // The file list takes the window while the app layer shows it (the page that started with no file, or the File menu's Files).
    if files::shown(state) {
        let k = shared_kit(state.theme);
        let mut layer = Vec::new();
        let page = files::page(state, &mut layer);
        return mount(cx, &k, page, layer);
    }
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
    let k = shared_kit(state.theme);
    let mut layer = Vec::new();
    let design = if panels::design_shown(state.app.state()) {
        panels::design(state, &k, &mut layer)
    } else {
        el().key("design-panel")
    };
    panels::dialogs(state, &k, &mut layer);
    let activity = activity::body(state, &mut layer);
    let unreviewed = state.app.state().activity.unreviewed_count;
    // The entries of the app layer's catalogue, in its order: the words, keys and whether each can run, for the menus and the tooltips.
    let entries = state.app.palette("", state.mac);
    let page = editor(
        state.app.state(),
        Info {
            theme: state.theme,
            file_name: &file,
            connection: &connection,
            activity_badge: tab_badge(unreviewed),
            activity_badge_label: tab_badge_label(unreviewed),
            entries: &entries,
            menu: state.menu,
        },
        Parts {
            // The feedback layer is a child of the canvas, as the text field is: it fills the room the cards leave, and only what it
            // draws takes the pointer.
            canvas: canvas(state).child(feedback::over_canvas(state)),
            // The list reads the rows it draws from the state when it is laid out, so it gets the way to read them and not the rows.
            layers: layers_panel(
                state.theme,
                state,
                |s: &State| s.app.state().layers.as_slice(),
                State::actor,
                |s: &mut State, action| s.act(action),
            ),
            design,
            activity,
            // The bar of the access screens: only for a person who is signed in (ADR-0022 slice 19b, Rune web).
            access: crate::access::bar_of(state),
        },
        HOOKS,
        &mut layer,
        |s: &mut State, action| s.act(action),
    );
    // The card of the palette or the sheet is the last, so it is above the menus too. The key releases the shell's Space needs go
    // to the root's handler (`keys::on_key_up`), which a release nothing else took reaches.
    overlay::build(state, &k, &mut layer);
    mount(cx, &k, page, layer).on_key_up(keys::on_key_up)
}

/// The app spec of a root.
pub fn spec(root: Root, init: fn() -> State) -> AppSpec<State> {
    match root {
        Root::Bar => crate::spec(init),
        Root::Editor => spec_with(init, view, EDITOR_WINDOW_SIZE),
    }
}

/// The app spec an entry point builds its window from: the one place that picks the root a shell opens. It is the editor
/// ([`Root::default`]), and the bar of Move and Undo only when the caller asks for it by name (`bar`: the page's `?root=bar`; the
/// desktop binary never does). The desktop binary (`main.rs`) and the browser page (`web.rs`, `live.rs` of `meldframe-web-rune`) both
/// call it, and a test of each reads that they do (`tests/default_root.rs`, `meldframe-web-rune`'s `tests/scene.rs`).
pub fn entry_spec(bar: bool, init: fn() -> State) -> AppSpec<State> {
    spec(if bar { Root::Bar } else { Root::default() }, init)
}
