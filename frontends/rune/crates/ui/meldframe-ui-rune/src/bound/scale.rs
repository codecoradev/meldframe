//! The type scale, the font slots and the durations of the token table as Rune values.

use meldframe_ui::tokens::{font_size, font_weight, line_height};
use rune::{Family, TextStyle};
use std::time::Duration;

/// A text style at a size and a weight of the scale, with the body line height of the scale.
pub fn text_style(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh((size * line_height::BODY).round())
}

/// The text of a control: the small size at the medium weight.
pub fn label() -> TextStyle {
    text_style(font_size::SMALL, font_weight::MEDIUM)
}

/// The text of a selected control or of a button that carries the action: the small size at the semibold weight.
pub fn label_strong() -> TextStyle {
    text_style(font_size::SMALL, font_weight::SEMIBOLD)
}

/// The caption size, for a count or a note: the caption size at the bold weight.
pub fn caption() -> TextStyle {
    text_style(font_size::CAPTION, font_weight::BOLD)
}

/// The body text in the mono face (a variable value, an id).
pub fn mono() -> TextStyle {
    text_style(font_size::SMALL, font_weight::REGULAR).family(font_family(true))
}

/// The font slot a face is loaded into: the sans stack of the token table is Inter and the mono one JetBrains Mono, and
/// the shell fills the two slots of `AppSpec::families` with them.
pub fn font_family(mono: bool) -> Family {
    if mono { Family::Mono } else { Family::Sans }
}

/// A duration of the table, which is in milliseconds, as a `Duration`.
pub fn duration_of(ms: f32) -> Duration {
    Duration::from_micros((ms * 1000.0).round() as u64)
}
