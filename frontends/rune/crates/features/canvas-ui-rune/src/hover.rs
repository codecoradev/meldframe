//! The outline of the node under the pointer, from `AppState::pointer` (the app layer's answer, which is none while a gesture
//! goes on or the select tool is not the tool) and the box `App::world_rect` gives it.

use crate::overlay::{at, on_screen};
use meldframe_app::{App, Camera};
use meldframe_ui_rune::{HOVER_ALPHA, OVERLAY_STROKE, colours};
use rune::El;

/// The outline of the hovered node, key `hover`; none for no hover, and none for a node that is selected (its box is drawn).
pub fn elements(app: &App, camera: &Camera) -> Vec<El> {
    let state = app.state();
    let Some(id) = state.pointer.hover.as_deref() else {
        return Vec::new();
    };
    if state.selection.iter().any(|s| s == id) {
        return Vec::new();
    }
    let Some(world) = app.world_rect(id) else {
        return Vec::new();
    };
    vec![
        at("hover", &on_screen(camera, &world))
            .border(OVERLAY_STROKE, colours().indicator.alpha(HOVER_ALPHA)),
    ]
}
