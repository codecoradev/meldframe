//! The controls the Rune views share: a button and a line of status, drawn from the tokens (U4). The crate holds no state
//! of the product and no rule (U2): a control is given its label, whether it can be used and what a press does.
//!
//! Every colour, size, stroke, type style and duration is read from [`bound`], the one place that turns a token of the table
//! of `meldframe-ui` into a Rune value; Rune's own theme and scales (`rune::tok`) are not read anywhere under `frontends/rune`
//! (`tests/one_place.rs` scans for them).

pub mod bound;
pub mod controls;
#[cfg(not(target_arch = "wasm32"))]
pub mod gallery;

use bound::{Colour, Theme, size, space};
use rune::{El, el, text};

/// Whether the chrome is drawn in the dark theme. One value for the whole front end until the app layer carries the person's
/// choice of appearance.
pub const THEME: Theme = Theme::Dark;

/// The height of the bar above the canvas, in points: a control and a step of space above and below it.
pub const BAR_HEIGHT: f32 = size::CONTROL_LG + 2.0 * space::S1;

/// The height of a button of the bar, in points.
pub const BUTTON_HEIGHT: f32 = size::CONTROL_MD;

/// The width of a button of the bar, in points: two of the tallest control.
pub const BUTTON_WIDTH: f32 = 2.0 * size::CONTROL_XL;

/// The width of the status text, in points: five control heights, wide enough for the longest words of a connection state.
pub const STATUS_WIDTH: f32 = 5.0 * size::CONTROL_LG;

/// The colour of a role in the theme of the chrome.
pub fn colour(role: Colour) -> rune::Color {
    bound::colour(THEME, role)
}

/// A button of the bar. `enabled` false draws it faded and turns a press into nothing. The key is what a test and the
/// accessibility tree find it by, and the label is what a person reads and what a screen reader says.
pub fn button<S: 'static>(
    key: &'static str,
    label: &'static str,
    enabled: bool,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let face = text(label).font(bound::label()).color(colour(Colour::Text));
    let b = el()
        .key(key)
        .role("button")
        .label(label)
        .size(BUTTON_WIDTH, BUTTON_HEIGHT)
        .radius(bound::radius::SM)
        .fill(colour(Colour::Control))
        .center()
        .disabled(!enabled)
        .child(face);
    if enabled {
        b.focusable(true).on_press(on_press)
    } else {
        b.opacity(bound::opacity::DISABLED)
    }
}

/// A line of status text. The text is given, already safe to show (U9).
pub fn status_line(key: &'static str, content: impl Into<String>) -> El {
    text(content)
        .key(key)
        .font(bound::label())
        .color(colour(Colour::TextSecondary))
        .w(STATUS_WIDTH)
}
