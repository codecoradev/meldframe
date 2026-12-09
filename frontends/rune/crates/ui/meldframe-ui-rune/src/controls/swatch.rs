//! The small square of a colour that a colour field, a variable's row and a chip show before the text.

use crate::bound::{self, HAIRLINE, radius, space};
use rune::{Color, El, el};

/// The colour a file's text for one comes to: the core takes `#` and 3, 4, 6 or 8 hex digits (`meldframe-core (check)`), and the token parser
/// takes 3, 6 and 8, so the four-digit form (`#rgba`) is written out as eight digits first. None for a text that is not a colour.
pub fn drawable(colour: &str) -> Option<Color> {
    let text = colour.trim();
    let digits = text
        .strip_prefix('#')
        .filter(|d| d.len() == 4 && d.is_ascii());
    match digits {
        Some(d) => {
            let wide: String = d.chars().flat_map(|c| [c, c]).collect();
            bound::parse(&format!("#{wide}")).ok()
        }
        None => bound::parse(colour).ok(),
    }
}

/// A swatch of `colour`, a `#hex` colour (the app layer and the core hold the colours of a file to those, in the forms of [`drawable`]), with
/// an edge of `edge`; a text that is not a colour is drawn as nothing and never stops the view. It is not in the accessibility tree: the
/// name of what it belongs to carries the colour.
pub fn swatch(colour: &str, edge: Color) -> El {
    let fill = drawable(colour).unwrap_or(Color::TRANSPARENT);
    el().key("swatch")
        .w(space::S4)
        .h(space::S4)
        .radius(radius::XS)
        .fill(fill)
        .border(HAIRLINE, edge)
        .a11y_hidden()
}
