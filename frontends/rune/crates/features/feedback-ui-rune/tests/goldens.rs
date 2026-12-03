//! The element tree of the layer for each banner state, in both themes, as goldens
//! (`tests/golden/<state>.<theme>.json`, `meldframe-kit/1`: the elements with their rectangle, fill, border and ink, and the
//! accessibility tree), byte stable across two runs. A golden says where each part is, in what colour and with which names; it does
//! not say how a focus ring looks (that is a pixel, and `meldframe-ui-rune`'s pixel test holds the controls' own).

mod common;

use common::live::layer_states;
use common::*;
use meldframe_ui_rune::bound::Theme;

#[test]
fn each_state_in_both_themes_is_its_golden_and_the_same_bytes_twice() {
    for _ in 0..2 {
        for theme in Theme::ALL {
            for (name, rt) in layer_states(theme) {
                golden(&name, &rt);
            }
        }
    }
}

#[test]
fn the_two_themes_differ_in_colour_and_not_in_place() {
    let dark = layer_states(Theme::Dark).remove(0).1;
    let light = layer_states(Theme::Light).remove(0).1;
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
