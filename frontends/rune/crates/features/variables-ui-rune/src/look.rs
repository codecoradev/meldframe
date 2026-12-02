//! The text styles of the panel's own notes, from the type scale.

use meldframe_ui_rune::bound::{font_size, font_weight, text_style};
use rune::TextStyle;

/// The small muted text of a note, a count or a heading's number.
pub(crate) fn note_font() -> TextStyle {
    text_style(font_size::CAPTION, font_weight::REGULAR)
}
