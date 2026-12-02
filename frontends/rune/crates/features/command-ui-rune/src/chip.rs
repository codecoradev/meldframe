//! A key drawn as a chip, the one look of a key in the sheet and in the palette.

use meldframe_ui_rune::bound::{self, Colour as C, HAIRLINE, radius, space};
use rune::{El, el, text};

/// One key as a chip: the field fill, a hairline `menu-border` edge, mono caption text.
pub(crate) fn chip(c: &impl Fn(C) -> rune::Color, key: &str) -> El {
    el().key(format!("key-{key}"))
        .px(space::S1)
        .radius(radius::XS)
        .fill(c(C::Field))
        .border(HAIRLINE, c(C::MenuBorder))
        .child(
            text(key.to_owned())
                .font(
                    bound::text_style(bound::font_size::CAPTION, bound::font_weight::REGULAR)
                        .family(bound::font_family(true)),
                )
                .color(c(C::TextMuted)),
        )
}
