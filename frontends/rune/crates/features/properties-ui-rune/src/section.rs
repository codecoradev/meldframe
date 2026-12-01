//! The frame of a section: a hairline above it, its title, and its body at the spacing of the table; and the two-column row of
//! fields the sections share.

use crate::ctx::Ctx;
use meldframe_ui_rune::bound::{Colour as C, HAIRLINE, font_size, font_weight, space, text_style};
use rune::{El, col, el, text};

/// A section named `title`: a group of that name in the tree, with a heading and the `body`.
pub(crate) fn section<S: 'static>(
    ctx: &Ctx<S>,
    key: &'static str,
    title: &'static str,
    body: Vec<El>,
) -> El {
    let heading = text(title)
        .key("title")
        .role("heading")
        .font(text_style(font_size::BODY, font_weight::SEMIBOLD))
        .color(ctx.c(C::TextStrong));
    let mut s = col()
        .key(key)
        .role("group")
        .label(title)
        .w_full()
        .gap(space::S3)
        .px(space::S4)
        .py(space::S4)
        .border_sides([HAIRLINE, 0.0, 0.0, 0.0], ctx.c(C::Hairline))
        .child(heading);
    for b in body {
        s = s.child(b);
    }
    s
}

/// Cells in two equal columns with a step of space between them.
pub(crate) fn pair(key: &'static str, cells: Vec<El>) -> El {
    let mut grid = el().key(key).w_full().equal_columns(2).gap(space::S2);
    for c in cells {
        grid = grid.child(c);
    }
    grid
}
