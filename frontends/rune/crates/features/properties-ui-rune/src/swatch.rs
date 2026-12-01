//! The small square of a colour that the colour fields and the chip of a fill show before the text.

use crate::ctx::Ctx;
use meldframe_ui_rune::bound::{self, Colour as C, HAIRLINE, radius, space};
use rune::{Color, El, el};

/// A swatch of `colour`, a `#hex` colour or the word `none` (the app layer and the core hold the colours of a file to those, so a text that is
/// neither is drawn as nothing and never stops the view).
pub(crate) fn swatch<S: 'static>(ctx: &Ctx<S>, colour: &str) -> El {
    let fill = bound::parse(colour).unwrap_or(Color::TRANSPARENT);
    el().key("swatch")
        .w(space::S4)
        .h(space::S4)
        .radius(radius::XS)
        .fill(fill)
        .border(HAIRLINE, ctx.c(C::Border))
        .a11y_hidden()
}
