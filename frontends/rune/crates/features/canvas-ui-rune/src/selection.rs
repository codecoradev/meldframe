//! The selection box and its resize handles. The box is the app layer's (`App::selection_rect` through the camera,
//! `canvas_overlay::selection_box`), and so are the handles that are offered and where they sit (`visible_handles`,
//! `handle_position`) and their size (`HANDLE_SIZE`, in screen points whatever the zoom): this module only draws them.

use crate::look::{self, STROKE};
use crate::overlay::at;
use meldframe_app::layout::canvas_overlay::{
    HANDLE_SIZE, handle_position, selection_box, visible_handles,
};
use meldframe_app::{App, Camera};
use meldframe_camera::Rect;
use meldframe_ui_rune::bound::Theme;
use rune::El;

/// The box of the selection, key `selection`, and one square for each handle the app layer offers, key `handle-<compass point>`.
/// None for no selection.
pub fn elements(app: &App, camera: &Camera, theme: Theme) -> Vec<El> {
    let Some(world) = app.selection_rect() else {
        return Vec::new();
    };
    let Some(b) = selection_box(camera, &[world]) else {
        return Vec::new();
    };
    let mut parts = vec![at("selection", &b).border(STROKE, look::selection(theme))];
    let size = HANDLE_SIZE;
    for h in visible_handles(&b) {
        let c = handle_position(&b, h);
        let square = Rect {
            x: c.x - size / 2.0,
            y: c.y - size / 2.0,
            w: size,
            h: size,
        };
        parts.push(
            at(
                format!("handle-{}", format!("{h:?}").to_lowercase()),
                &square,
            )
            .fill(look::handle(theme))
            .border(STROKE, look::selection(theme)),
        );
    }
    parts
}
