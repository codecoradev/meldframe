//! The window's bar root and the app spec of every root: the bar with Move, Undo and the connection state over the canvas, and the hooks Rune runs.

use meldframe_app::{Action, Connection, Direction};
use meldframe_ui_rune::bound::{self, Colour, space};
use meldframe_ui_rune::controls::mount;
use meldframe_ui_rune::{BAR_HEIGHT, THEME, button, colour, status_line};
use rune::{AppSpec, Cx, El, col, row};
use text_edit_ui_rune::field;

use crate::state::{State, status_words};
use crate::{keys, overlay};

/// The size the window opens at, in points.
pub const WINDOW_SIZE: (f32, f32) = (900.0, 640.0);

/// The canvas with the field of a text edit laid over it when the app layer has one open (E8.3.8): what both roots draw as the
/// canvas. The field is a child of the canvas, so it is placed in the canvas's own points.
pub(crate) fn canvas(state: &State) -> El {
    let field = field(
        &state.text,
        &state.app,
        state.theme,
        |s: &mut State| s.text.edit_mut(),
        |s: &mut State, action| s.act(action),
    );
    canvas_ui_rune::view_themed_with_space(
        &state.app,
        &state.shape,
        |s: &mut State, actions| {
            for action in actions {
                s.act(action);
            }
        },
        field,
        state.theme,
        state.space_flag(),
    )
}

/// The window: a bar with Move, Undo and the connection state over the canvas, and the card of the overlay that is open (the command
/// palette or the shortcut sheet) over both.
pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    let shown = state.app.state();
    // What the app layer takes: a halted connection drops every change, and the app layer says whether the very press the
    // button sends (a coarse nudge to the right) would move something and be accepted.
    let live = shown.connection != Connection::Halted;
    let can_move = live && state.app.can_nudge(Direction::Right, true);
    let bar = row()
        .key("bar")
        .h(BAR_HEIGHT)
        .w_full()
        .center_y()
        .gap(space::S2)
        .px(space::S3)
        .fill(colour(Colour::Surface))
        .child(button("move", "Move", can_move, |s: &mut State| {
            // The step is the app layer's rule (`Action::Nudge`): the coarse one, 10 units, to the right.
            s.act(Action::Nudge {
                direction: Direction::Right,
                coarse: true,
            });
        }))
        .child(button(
            "undo",
            "Undo",
            live && shown.history.can_undo,
            |s: &mut State| s.act(Action::Undo {}),
        ))
        .child(status_line("status", status_words(state)));
    let page = col().w_full().h_full().child(bar).child(canvas(state));
    // The page is always rooted, with an overlay open or not: Rune hands the focus back by the path of what had it. The key
    // releases the shell's Space needs go to the root's handler (`keys::on_key_up`), which a release nothing else took reaches.
    let k = bound::shared_kit(THEME);
    let mut layer = Vec::new();
    overlay::build(state, &k, &mut layer);
    mount(cx, &k, page, layer).on_key_up(keys::on_key_up)
}

/// The app spec of the window, made from how its state is built. Rune's `setup` starts the network half with its waker, and
/// `poll` (run on every frame and on every wake) hands what the network brought to the app layer. The hooks run on every
/// host (the web runtime calls them like a window does), so one spec covers the desktop and the browser.
pub fn spec(init: fn() -> State) -> AppSpec<State> {
    spec_with(init, view, WINDOW_SIZE)
}

/// [`spec`] for another root view and the size the window opens at: the hooks are the same, so the root is the one thing that differs
/// (`editor::Root`).
pub(crate) fn spec_with(
    init: fn() -> State,
    root: fn(&State, &mut Cx<State>) -> El,
    size: (f32, f32),
) -> AppSpec<State> {
    let spec = AppSpec {
        on_key: Some(keys::on_key),
        ..AppSpec::new("Meldframe", size, init, root)
    };
    #[cfg(target_arch = "wasm32")]
    let spec = AppSpec {
        setup: Some(|state: &mut State, wake: rune::Waker| state.start_web(wake)),
        poll: Some(|state: &mut State, t: f64, tx: &mut rune::Tx| {
            let drained = state.drain_web();
            let images = state.pump_images(t, tx);
            state.follow_layers(tx);
            state.focus_dialogs(tx);
            state.focus_error_page(tx);
            state.poll_toast(t, tx) || drained || images
        }),
        ..spec
    };
    #[cfg(not(target_arch = "wasm32"))]
    let spec = AppSpec {
        setup: Some(|state: &mut State, wake: meldframe_net::Waker| state.start(wake)),
        poll: Some(|state: &mut State, t: f64, tx: &mut rune::Tx| {
            let drained = state.drain();
            let images = state.pump_images(t, tx);
            state.follow_layers(tx);
            state.focus_dialogs(tx);
            state.focus_error_page(tx);
            state.poll_toast(t, tx) || drained || images
        }),
        ..spec
    };
    spec
}
