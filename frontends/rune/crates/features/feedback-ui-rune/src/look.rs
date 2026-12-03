//! What the views share: the tone pairs of `DESIGN.md` 3.2, the type style at the regular weight and the floating shadow. Every value is
//! read from the tokens through `meldframe-ui-rune`'s `bound` (U4).

use crate::banner::Tone;
use meldframe_ui_rune::bound::{
    self, Colour, Effect, Theme, colour, font_size, font_weight, shadow,
};
use rune::{Color, El, TextStyle};

/// The fill and the ink of a tone: the warning text on its fill, the pale danger text on its fill.
pub(crate) fn tone(theme: Theme, tone: Tone) -> (Color, Color) {
    let (fill, ink) = match tone {
        Tone::Warning => (Colour::WarningBg, Colour::Warning),
        Tone::Danger => (Colour::DangerBg, Colour::DangerText),
    };
    (colour(theme, fill), colour(theme, ink))
}

/// A text style of the scale at the regular weight.
pub(crate) fn regular(size: f32) -> TextStyle {
    bound::text_style(size, font_weight::REGULAR)
}

/// The small size, the one of a banner, a toast and a detail.
pub(crate) fn small() -> TextStyle {
    regular(font_size::SMALL)
}

/// `el` lifted over what is under it with the floating shadow of the table.
pub(crate) fn floating(theme: Theme, el: El) -> El {
    match shadow(theme, Effect::ShadowFloat) {
        Some(s) => el.box_shadow(s),
        None => el,
    }
}
