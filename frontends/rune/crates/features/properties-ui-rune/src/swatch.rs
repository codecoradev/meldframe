//! The small square of a colour that the colour fields and the chip of a fill show before the text.

use meldframe_ui_rune::bound::{self, HAIRLINE, radius, space};
use rune::{Color, El, el};

/// A swatch of `colour`, a `#hex` colour or the word `none` (the app layer and the core hold the colours of a file to those, so a text that is
/// neither is drawn as nothing and never stops the view).
pub(crate) fn swatch(colour: &str, edge: Color) -> El {
    let fill = bound::parse(colour).unwrap_or(Color::TRANSPARENT);
    el().key("swatch")
        .w(space::S4)
        .h(space::S4)
        .radius(radius::XS)
        .fill(fill)
        .border(HAIRLINE, edge)
        .a11y_hidden()
}
