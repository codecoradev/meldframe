//! The overlay of the canvas: what is drawn over the scene in screen points and does not scale with the zoom, from the data the
//! app layer exposes (the selection, the hover and the preview of a gesture). It is a few small elements, one for each thing
//! drawn and each found by its key, so a tree dump of the window carries every rectangle the app layer asked for. The overlay is
//! no part of the cached scene shape: it is made again by every view, which costs a handful of elements, and it holds no hit
//! (an element with no handler takes no press), so a press under it reaches the canvas.

use crate::{gesture, hover, selection};
use meldframe_app::{App, Camera};
use meldframe_camera::Rect;
use meldframe_ui_rune::THEME;
use meldframe_ui_rune::bound::Theme;
use rune::{El, el};

/// The overlay element for the app's state: the hover, the selection box with its handles, and the gesture that is going on, in
/// that order from the back. None when there is nothing to draw.
pub fn overlay(app: &App) -> Option<El> {
    overlay_themed(app, THEME)
}

/// [`overlay`] drawn in the colours of `theme`'s table.
pub fn overlay_themed(app: &App, theme: Theme) -> Option<El> {
    let camera = app.state().camera;
    let parts: Vec<El> = hover::elements(app, &camera, theme)
        .into_iter()
        .chain(selection::elements(app, &camera, theme))
        .chain(gesture::elements(app, &camera, theme))
        .collect();
    (!parts.is_empty()).then(|| {
        el().key("overlay")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .children(parts)
    })
}

/// An element of a given key placed at a rectangle of the canvas, in points: the base of each part of the overlay.
pub(crate) fn at(key: impl Into<String>, r: &Rect) -> El {
    el().key(key.into())
        .pin(Some(r.x as f32), Some(r.y as f32), None, None)
        .size(r.w as f32, r.h as f32)
}

/// A rectangle of the world on the screen of `camera`: `meldframe_camera::rect_to_screen`, the one mapping.
pub(crate) fn on_screen(camera: &Camera, world: &Rect) -> Rect {
    meldframe_camera::rect_to_screen(camera, world)
}
