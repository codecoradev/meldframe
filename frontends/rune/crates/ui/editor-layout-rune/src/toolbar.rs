//! The tool bar at the bottom centre: the five tools, the New frame menu, undo and redo, in a floating bar of the card's surface,
//! as 36 point icon buttons (`meldframe_ui_rune::controls::IconButton` with the glyphs of `meldframe_ui_rune::icons`), each named
//! and with the key the app layer's table gives for it in its tooltip. Which tool is on, and whether undo and redo can go, are the
//! app layer's (`AppState::tool`, `AppState::history`); a press sends `SetTool`, `Undo` or `Redo`, and the New frame menu runs an
//! entry of the app layer's catalogue (`menus`).
//!
//! Not drawn: the two panel toggles of the web bar (Layers panel and Right panel): the headers of the cards carry them, and the keys
//! Option+1 and Option+2 are the app layer's.

use crate::controls::{Hooks, Send, glyph};
use crate::measure::{BAR_BOTTOM, BAR_PADDING, BAR_SPACING};
use crate::menus::{self, MenuId};
use meldframe_app::{Action, AppState, PaletteEntry, Tool};
use meldframe_ui_rune::bound::{Colour, Effect, Theme, colour, radius, shadow, shared_kit, size};
use meldframe_ui_rune::controls::{ControlSize, IconButton};
use meldframe_ui_rune::icons;
use rune::{El, Icon, el, row};

/// The tools, in the order of the bar: the tool, the key of its button, the name a person and a screen reader get, and the glyph.
const TOOLS: [(Tool, &str, &str, &Icon); 5] = [
    (Tool::Select, "tool-select", "Select", &icons::SELECT),
    (Tool::Frame, "tool-frame", "Frame", &icons::FRAME),
    (
        Tool::Rectangle,
        "tool-rectangle",
        "Rectangle",
        &icons::RECTANGLE,
    ),
    (Tool::Ellipse, "tool-ellipse", "Ellipse", &icons::ELLIPSE),
    (Tool::Text, "tool-text", "Text", &icons::TEXT),
];

/// The side of a button of the bar: the largest icon button, 36 points.
const BUTTON: f32 = size::CONTROL_XL;

/// The width of the line between two groups of the bar, and of the border of the bar, in points.
const DIVIDER_WIDTH: f32 = 1.0;
const BAR_LINE: f32 = 1.0;

/// The height of the line between two groups: 20 points, the web bar's `h-5`.
const DIVIDER_HEIGHT: f32 = size::CONTROL_SM - 4.0;

/// The line between two groups: a divider of the table.
fn divider(theme: Theme) -> El {
    el().w(DIVIDER_WIDTH)
        .h(DIVIDER_HEIGHT)
        .fill(colour(theme, Colour::Divider))
}

/// The height of the bar: a button and the padding around it. The border is drawn inside the bar and takes no room.
pub(crate) fn bar_height() -> f32 {
    BUTTON + 2.0 * BAR_PADDING
}

/// The shortcut of the entry `id`, as the catalogue writes it for the platform.
fn shortcut(entries: &[PaletteEntry], id: &str) -> Option<String> {
    entries
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| e.shortcut.clone())
}

/// The bar, centred over the width it is given and `BAR_BOTTOM` points above the bottom edge. The strip it stands in takes no
/// pointer: only the bar does. The surface of the New frame menu goes in `layer`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn toolbar<S: 'static>(
    theme: Theme,
    state: &AppState,
    entries: &[PaletteEntry],
    open: Option<MenuId>,
    hooks: Hooks<S>,
    send: &Send<S>,
    layer: &mut Vec<El>,
) -> El {
    let kit = shared_kit(theme);
    let history = &state.history;
    let button = |key, label, icon, on: Option<bool>, enabled, action: Action| {
        glyph(
            send,
            theme,
            key,
            label,
            icon,
            ControlSize::Large,
            shortcut(entries, key).as_deref(),
            on,
            enabled,
            action,
        )
    };
    let bar = row()
        .key("toolbar")
        .role("toolbar")
        .label("Tools")
        .center_y()
        .gap(BAR_SPACING)
        .padding(BAR_PADDING)
        .fill(colour(theme, Colour::Surface))
        .border(BAR_LINE, colour(theme, Colour::Border))
        .radius(radius::LG);
    let bar = match shadow(theme, Effect::ShadowFloat) {
        Some(s) => bar.box_shadow(s),
        None => bar,
    };
    let bar = TOOLS.iter().fold(bar, |bar, &(tool, key, label, icon)| {
        bar.child(button(
            key,
            label,
            icon,
            Some(state.tool == tool),
            true,
            Action::SetTool { tool },
        ))
    });
    // The trigger of the New frame menu is an icon button like the rest; a press opens the menu, or closes it when it is open.
    let toggle = hooks.set_menu;
    let next = if open == Some(MenuId::NewFrame) {
        None
    } else {
        Some(MenuId::NewFrame)
    };
    let plus = IconButton::new("frame-presets", "New frame", &icons::PLUS)
        .size(ControlSize::Large)
        .on_press(move |s: &mut S| toggle(s, next))
        .build(&kit);
    let bar = bar
        .child(divider(theme))
        .child(menus::new_frame(&kit, hooks, open, entries, plus, layer))
        .child(divider(theme))
        .child(button(
            "undo",
            "Undo",
            &icons::UNDO,
            None,
            history.can_undo,
            Action::Undo {},
        ))
        .child(button(
            "redo",
            "Redo",
            &icons::REDO,
            None,
            history.can_redo,
            Action::Redo {},
        ));
    row()
        .key("toolbar-strip")
        .justify_center()
        .pin(Some(0.0), None, Some(0.0), Some(BAR_BOTTOM))
        .child(bar)
}
