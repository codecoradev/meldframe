//! The status strip: the state of the connection and the zoom, at the bottom right, clear of the right card.
//!
//! The zoom readout is a button that opens a menu of zoom in, zoom out, 100%, fit all and zoom to selection (`menus::zoom`): each row
//! is the entry of the app layer's catalogue with the same id, which runs `Action::Camera`.

use crate::controls::Hooks;
use crate::measure::{BAR_BOTTOM, status_right};
use crate::menus::{self, MenuId};
use meldframe_app::{AppState, Connection, PaletteEntry};
use meldframe_ui_rune::bound::{Colour, Theme, colour, label, radius, shared_kit, space};
use meldframe_ui_rune::controls::{Button, Size, Variant};
use rune::{El, col, el, row, text};

/// The size of the dot that says whether the connection is live, in points.
const DOT: f32 = space::S2;

/// The zoom as the readout writes it: the camera's zoom as a whole percent, `100%`.
pub fn zoom_text(zoom: f64) -> String {
    format!("{}%", (zoom * 100.0).round())
}

/// The strip. `words` is what the connection state says, already worded and safe to show (the host words it; no text of a
/// server is shown here). It stands above the tool bar's row, so it is clear of it at any width.
#[allow(clippy::too_many_arguments)]
pub(crate) fn status<S: 'static>(
    theme: Theme,
    state: &AppState,
    words: &str,
    bar_height: f32,
    entries: &[PaletteEntry],
    open: Option<MenuId>,
    hooks: Hooks<S>,
    layer: &mut Vec<El>,
) -> El {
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
    // The trigger shows the percent and is named "Zoom 100%"; a press opens the menu, or closes it when it is open.
    let percent = zoom_text(state.camera.zoom);
    let toggle = hooks.set_menu;
    let next = if open == Some(MenuId::Zoom) {
        None
    } else {
        Some(MenuId::Zoom)
    };
    let kit = shared_kit(theme);
    let trigger = Button::new("zoom", percent.clone())
        .variant(Variant::Ghost)
        .size(Size::Small)
        .on_press(move |s: &mut S| toggle(s, next))
        .build(&kit)
        .label(format!("Zoom {percent}"));
    let zoom = menus::zoom(&kit, hooks, open, entries, trigger, layer);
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
