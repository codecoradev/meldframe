//! The floating cards: a card with a header of 52 points and a hairline under it, and the folded form a card takes when its
//! panel is closed. A card is a panel of the editor and nothing in it is decided here: the body is the host's.

use crate::measure::{FOLDED_INSET, HEADER, PANEL_INSET};
use meldframe_ui_rune::bound::{Colour, Effect, Theme, colour, radius, shadow, space};
use rune::{El, col, el, row};

/// The width of the border of a card and of the hairline under its header, in points.
const LINE: f32 = 1.0;

/// The key of the Layers card, open.
pub const LAYERS_CARD: &str = "layers-card";
/// The key of the left card, folded.
pub const FOLDED_LEFT_CARD: &str = "top-left-card";
/// The key of the right card, open.
pub const RIGHT_CARD: &str = "right-card";
/// The key of the right card, folded.
pub const FOLDED_RIGHT_CARD: &str = "top-right-card";

/// The four cards, the places that keep the plain keys for what is inside them (the web layout marks them `data-owns-keys`): a shell
/// that says where the focus is says `KeyFocus::Region` for a control inside one of them, and `Control` for the tool bar and the
/// status strip, which are not cards.
pub const CARD_KEYS: [&str; 4] = [LAYERS_CARD, FOLDED_LEFT_CARD, RIGHT_CARD, FOLDED_RIGHT_CARD];

/// A card: the surface colour, a line of the border colour, a corner of the panel radius and the float shadow, with what
/// overflows it cut off. `key` and `label` are how a test and the accessibility tree find it (a landmark).
pub(crate) fn card(theme: Theme, key: &'static str, label: &'static str) -> El {
    let c = col()
        .key(key)
        .role("complementary")
        .label(label)
        .fill(colour(theme, Colour::Surface))
        .border(LINE, colour(theme, Colour::Border))
        .radius(radius::LG)
        .clip_soft(0.0);
    match shadow(theme, Effect::ShadowFloat) {
        Some(s) => c.box_shadow(s),
        None => c,
    }
}

/// The items of a row, centred, spaced by the second step of the space scale.
fn strip(height: f32, items: Vec<El>) -> El {
    items.into_iter().fold(
        row()
            .h(height)
            .w_full()
            .center_y()
            .gap(space::S2)
            .px(space::S2),
        El::child,
    )
}

/// The header of an open card: 52 points high with the hairline as its last line.
pub(crate) fn header(
    theme: Theme,
    key: &'static str,
    line_key: &'static str,
    items: Vec<El>,
) -> El {
    let line = el()
        .key(line_key)
        .h(LINE)
        .w_full()
        .fill(colour(theme, Colour::Hairline));
    col()
        .key(key)
        .w_full()
        .h(HEADER)
        .child(strip(HEADER - LINE, items))
        .child(line)
}

/// A card of the left side, open: `PANEL_INSET` from the top, the bottom and the left edge, and `width` wide.
pub(crate) fn open_left(card: El, width: f32) -> El {
    card.w(width).pin(
        Some(PANEL_INSET),
        Some(PANEL_INSET),
        None,
        Some(PANEL_INSET),
    )
}

/// A card of the right side, open.
pub(crate) fn open_right(card: El, width: f32) -> El {
    card.w(width).pin(
        None,
        Some(PANEL_INSET),
        Some(PANEL_INSET),
        Some(PANEL_INSET),
    )
}

/// The folded form: a card as high as a header, `FOLDED_INSET` from the top and from the side it belongs to, as wide as its
/// items.
pub(crate) fn folded(card: El, left: bool, items: Vec<El>) -> El {
    // The border is drawn inside the card and takes no room, so the strip is as high as the card and its items sit as far from
    // the top as from the bottom.
    let card = card.h(HEADER).child(items.into_iter().fold(
        row().h(HEADER).center_y().gap(space::S2).px(space::S2),
        El::child,
    ));
    if left {
        card.pin(Some(FOLDED_INSET), Some(FOLDED_INSET), None, None)
    } else {
        card.pin(None, Some(FOLDED_INSET), Some(FOLDED_INSET), None)
    }
}
