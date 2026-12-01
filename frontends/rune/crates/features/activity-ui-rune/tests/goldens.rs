//! The element tree of the panel for each state the web copies have, in both themes, as goldens (`tests/golden/<state>.<theme>.json`,
//! `meldframe-kit/1`: the elements with their rectangle, fill, border and ink, and the accessibility tree), byte stable across two runs.
//! A golden says where each part is and in what colour, and which names it has; it does not say how a focus ring or a dimmed control
//! looks (those are pixels).

mod common;

use common::states::states;
use common::*;
use meldframe_ui_rune::bound::Theme;

#[test]
fn each_state_in_both_themes_is_its_golden_and_the_same_bytes_twice() {
    for theme in Theme::ALL {
        for (name, rt) in states(theme) {
            golden(&name, &rt);
        }
    }
    // The second pass builds every state again: a golden that depended on how the window was reached would differ.
    for theme in Theme::ALL {
        for (name, rt) in states(theme) {
            golden(&name, &rt);
        }
    }
}

#[test]
fn the_two_themes_differ_in_colour_and_not_in_place() {
    let (dark, light) = (
        window(Theme::Dark, fixtures::busy()),
        window(Theme::Light, fixtures::busy()),
    );
    let (a, b) = (dark.elements(), light.elements());
    assert_eq!(a.len(), b.len());
    assert!(
        a.iter()
            .zip(&b)
            .all(|(x, y)| x.key == y.key && x.rect == y.rect),
        "the same rectangles"
    );
    assert!(
        a.iter().zip(&b).any(|(x, y)| x.fill.hex() != y.fill.hex()),
        "other colours"
    );
}
