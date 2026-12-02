//! The status strip: the state of the connection and the zoom, at the bottom right, clear of the right card.
//!
//! Waits for the kit: the zoom readout opens a menu of zoom in, zoom out, 100%, fit all and zoom to selection in the design; a
//! menu is a kit control that `meldframe-ui-rune` does not have yet, so the readout is text and the commands stay on the keys
//! (`Action::Camera`).

use crate::measure::{BAR_BOTTOM, status_right};
use meldframe_app::{AppState, Connection};
use meldframe_ui_rune::bound::{Colour, Theme, colour, label, radius, space};
use rune::{El, col, el, row, text};

/// The size of the dot that says whether the connection is live, in points.
const DOT: f32 = space::S2;

/// The zoom as the readout writes it: the camera's zoom as a whole percent, `100%`.
pub fn zoom_text(zoom: f64) -> String {
    format!("{}%", (zoom * 100.0).round())
}

/// The strip. `words` is what the connection state says, already worded and safe to show (the host words it; no text of a
/// server is shown here). It stands above the tool bar's row, so it is clear of it at any width.
pub(crate) fn status(theme: Theme, state: &AppState, words: &str, bar_height: f32) -> El {
    let live = state.connection == Connection::Live;
    let dot_colour = colour(
        theme,
        if live {
            Colour::Success
        } else {
            Colour::Warning
        },
    );
    let text_colour = colour(theme, Colour::TextMuted);
    let connection = row()
        .key("connection")
        .role("status")
        .center_y()
        .gap(space::S2)
        .child(el().size(DOT, DOT).radius(radius::PILL).fill(dot_colour))
        .child(text(words.to_owned()).font(label()).color(text_colour));
    let zoom = text(zoom_text(state.camera.zoom))
        .key("zoom")
        .label(format!("Zoom {}", zoom_text(state.camera.zoom)))
        .font(label())
        .color(text_colour);
    // Above the bar (`BAR_BOTTOM`, its height and a gap): the bar is centred and as wide as its buttons, the strip is at the
    // side, and they must not meet at any window width.
    col()
        .key("status-strip")
        .items_end()
        .gap(space::S1)
        .pin(
            None,
            None,
            Some(status_right(state.panels.properties, state.right_tab)),
            Some(BAR_BOTTOM + bar_height + space::S2),
        )
        .child(connection)
        .child(zoom)
}
