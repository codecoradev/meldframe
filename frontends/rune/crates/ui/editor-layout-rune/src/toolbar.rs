//! The tool bar at the bottom centre: the five tools, undo and redo, in a floating bar of the card's surface. Which tool is on,
//! and whether undo and redo can go, are the app layer's (`AppState::tool`, `AppState::history`); a press sends `SetTool`,
//! `Undo` or `Redo`.
//!
//! Waits for the kit: the design draws 36 point icon buttons with a tooltip that shows the shortcut, and a New frame menu with
//! the presets between the tools and undo. The kit has an icon button but no icons to draw the tools with, and no tooltip and no
//! menu, so the tools are its text buttons (the selected one in the chip colours, `aria-pressed`), and New frame is missing.

use crate::controls::{Send, pressing, toggle};
use crate::measure::{BAR_BOTTOM, BAR_PADDING, BAR_SPACING};
use meldframe_app::{Action, AppState, Tool};
use meldframe_ui_rune::bound::{Colour, Effect, Theme, colour, radius, shadow, space};
use rune::{El, el, row};

/// The tools, in the order of the bar: the tool, the key of its button, the name a person and a screen reader get.
const TOOLS: [(Tool, &str, &str); 5] = [
    (Tool::Select, "tool-select", "Select"),
    (Tool::Frame, "tool-frame", "Frame"),
    (Tool::Rectangle, "tool-rectangle", "Rectangle"),
    (Tool::Ellipse, "tool-ellipse", "Ellipse"),
    (Tool::Text, "tool-text", "Text"),
];

/// The width of a button of the bar: two steps of the largest space token, as wide as the longest of the tool names takes, the
/// same for each so the bar does not change width with the words. A bar of the kit's text buttons at their own widths and the
/// spacing would be a different width for each name; this one is 493 points (seven buttons of 64, the divider, seven gaps of 4 and the padding of 8 on each side), inside the 504 the bar may take at 1280 wide with
/// the Activity tab open; the 36 point icon button of the design would make it narrower.
const BUTTON_WIDTH: f32 = 2.0 * space::S6;

/// The width of the line between two groups of the bar, and of the border of the bar, in points.
const DIVIDER_WIDTH: f32 = 1.0;
const BAR_LINE: f32 = 1.0;

/// The line between two groups: a divider of the table, as high as a button.
fn divider(theme: Theme) -> El {
    el().w(DIVIDER_WIDTH)
        .h(meldframe_ui_rune::BUTTON_HEIGHT)
        .fill(colour(theme, Colour::Divider))
}

/// The height of the bar: a button and the padding around it. The border is drawn inside the bar and takes no room.
pub(crate) fn bar_height() -> f32 {
    meldframe_ui_rune::BUTTON_HEIGHT + 2.0 * BAR_PADDING
}

/// The bar, centred over the width it is given and `BAR_BOTTOM` points above the bottom edge. The strip it stands in takes no
/// pointer: only the bar does.
pub(crate) fn toolbar<S: 'static>(theme: Theme, state: &AppState, send: &Send<S>) -> El {
    let tools = TOOLS.iter().map(|&(tool, key, label)| {
        toggle(
            send,
            theme,
            key,
            label,
            state.tool == tool,
            Action::SetTool { tool },
        )
        .w(BUTTON_WIDTH)
    });
    let history = &state.history;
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
    let bar = tools
        .fold(bar, El::child)
        .child(divider(theme))
        .child(
            pressing(
                send,
                theme,
                "undo",
                "Undo",
                history.can_undo,
                Action::Undo {},
            )
            .w(BUTTON_WIDTH),
        )
        .child(
            pressing(
                send,
                theme,
                "redo",
                "Redo",
                history.can_redo,
                Action::Redo {},
            )
            .w(BUTTON_WIDTH),
        );
    row()
        .key("toolbar-strip")
        .justify_center()
        .pin(Some(0.0), None, Some(0.0), Some(BAR_BOTTOM))
        .child(bar)
}
