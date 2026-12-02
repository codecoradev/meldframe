//! The rules of where the chrome sits, with no window: the Rust counterpart of the rules of `packages/web-shell/src/layout.test.ts`.

use editor_layout_rune::measure::{
    BAR_GAP, PANEL_INSET, Reserved, reserved, right_width, status_right,
};
use meldframe_app::RightTab;

#[test]
fn the_right_card_is_288_on_the_design_side_and_360_on_the_activity_tab() {
    assert_eq!(right_width(RightTab::Design), 288.0);
    assert_eq!(right_width(RightTab::Activity), 360.0);
}

#[test]
fn an_open_card_reserves_its_inset_and_width_and_a_folded_one_nothing() {
    assert_eq!(
        reserved(true, true, RightTab::Design),
        Reserved {
            left: PANEL_INSET + 260.0,
            right: PANEL_INSET + 288.0
        }
    );
    assert_eq!(
        reserved(false, false, RightTab::Design),
        Reserved {
            left: 0.0,
            right: 0.0
        }
    );
    // A card that is open reserves its room alone: the other one's state does not move it.
    assert_eq!(reserved(true, false, RightTab::Activity).right, 0.0);
    assert_eq!(
        reserved(false, true, RightTab::Activity).right,
        PANEL_INSET + 360.0
    );
}

#[test]
fn the_bar_of_the_design_clears_both_open_cards_at_1440_and_1280_even_on_the_activity_tab() {
    for window in [1440.0, 1280.0] {
        for tab in [RightTab::Design, RightTab::Activity] {
            assert!(
                reserved(true, true, tab).clears(window, 480.0),
                "{window} {tab:?}"
            );
        }
    }
}

#[test]
fn says_no_when_a_bar_would_touch_a_card() {
    assert!(!reserved(true, true, RightTab::Design).clears(1024.0, 480.0));
    assert!(!reserved(true, true, RightTab::Design).clears(1280.0, 800.0));
    // 504 is the widest bar that keeps its gap at 1280 with the Activity tab, and one point more is not.
    assert!(reserved(true, true, RightTab::Activity).clears(1280.0, 504.0));
    assert!(!reserved(true, true, RightTab::Activity).clears(1280.0, 505.0));
}

#[test]
fn the_status_strip_stands_past_the_right_card_when_it_is_open() {
    assert_eq!(
        status_right(true, RightTab::Design),
        PANEL_INSET + 288.0 + BAR_GAP
    );
    assert_eq!(
        status_right(true, RightTab::Activity),
        PANEL_INSET + 360.0 + BAR_GAP
    );
    assert_eq!(status_right(false, RightTab::Design), 24.0);
}
