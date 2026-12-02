//! Where the chrome sits, in points, from the size and space tokens of `DESIGN.md` (the section on sizes and the layout
//! rules): one function of the open panels, so the canvas, the cards and the status never overlap, and a test reads the same
//! numbers. It is the Rust counterpart of `packages/web-shell/src/layout.ts` (`reserved`, `rightWidth`, `barClear`); the web
//! file stays as it is until E8.6.

use meldframe_app::RightTab;
use meldframe_ui_rune::bound::{size, space};

/// The inset of an open card from the window edge (the Panels board): 12.
pub const PANEL_INSET: f32 = space::S3;

/// The inset of a folded card from the window edge: 16.
pub const FOLDED_INSET: f32 = space::S4;

/// The room kept between a card and the tool bar: 16.
pub const BAR_GAP: f32 = space::S4;

/// The distance of the tool bar from the bottom edge: 20, which is not a step of the space scale, so it is the sum of two.
pub const BAR_BOTTOM: f32 = space::S4 + space::S1;

/// The space between two controls of the tool bar, and the padding around them: 4 and 8.
pub const BAR_SPACING: f32 = space::S1;
pub const BAR_PADDING: f32 = space::S2;

/// The height of a card's header, and of a folded card: 52.
pub const HEADER: f32 = size::TOP_CARD;

/// The width of the Layers card: 260.
pub const LAYERS_WIDTH: f32 = size::LAYERS;

/// The distance of the status strip from the right edge when the right card is folded: 24.
pub const STATUS_INSET: f32 = space::S5;

/// The width of the right card on a tab (`AppState::right_tab`): the Design side is 288 wide, the Activity tab 360.
pub fn right_width(tab: RightTab) -> f32 {
    match tab {
        RightTab::Design => size::INSPECTOR,
        RightTab::Activity => size::ACTIVITY,
    }
}

/// Where the open cards end: the left one at `left` points from the left edge, the right one at `right` points from the
/// right edge. The canvas keeps the area between, so a fit, a handle or a click is never under a card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reserved {
    pub left: f32,
    pub right: f32,
}

/// The room the open cards take.
pub fn reserved(layers_open: bool, right_open: bool, tab: RightTab) -> Reserved {
    Reserved {
        left: if layers_open {
            PANEL_INSET + LAYERS_WIDTH
        } else {
            0.0
        },
        right: if right_open {
            PANEL_INSET + right_width(tab)
        } else {
            0.0
        },
    }
}

/// The window's own measures at a size: the rule the layout answers to and the tests judge it by.
impl Reserved {
    /// Whether a tool bar of width `bar`, centred in a window of width `window`, keeps [`BAR_GAP`] from both open cards.
    pub fn clears(&self, window: f32, bar: f32) -> bool {
        let start = (window - bar) / 2.0;
        start >= self.left + BAR_GAP && window - start - bar >= self.right + BAR_GAP
    }
}

/// The distance of the status strip from the right edge: past the right card and the gap when it is open.
pub fn status_right(right_open: bool, tab: RightTab) -> f32 {
    if right_open {
        PANEL_INSET + right_width(tab) + BAR_GAP
    } else {
        STATUS_INSET
    }
}
