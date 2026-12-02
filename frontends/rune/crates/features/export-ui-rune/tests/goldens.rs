//! The element tree of the section for each state the web copy has, in both themes, as goldens (`tests/golden/<state>.<theme>.json`,
//! `meldframe-kit/1`: the elements with their rectangle, fill, border and ink, and the accessibility tree), byte stable across two
//! runs. A golden says where each part is, in what colour, and which names it has; it does not say how a focus ring or a disabled
//! button looks (those are pixels, and `meldframe-ui-rune`'s pixel test holds the controls' own).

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
        states(Theme::Dark).remove(0).1,
        states(Theme::Light).remove(0).1,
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

#[test]
fn the_states_differ_where_the_app_layer_does() {
    let all = states(Theme::Dark);
    let plans: Vec<_> = all
        .iter()
        .map(|(_, rt)| {
            let e = element(rt, "export-png").map(|e| e.focusable);
            (e, text_under(rt, "export-plan"))
        })
        .collect();
    // ready, 2x: a button that can be pressed; too large, no scale fits: a disabled one; and four different plans.
    assert_eq!(
        plans.iter().map(|p| p.0).collect::<Vec<_>>(),
        [Some(true), Some(true), Some(false), Some(false)]
    );
    let mut words: Vec<_> = plans.iter().map(|p| p.1.clone()).collect();
    words.sort();
    words.dedup();
    assert_eq!(words.len(), 4, "{words:?}");
}

fn text_under<S>(rt: &rune::Runtime<S>, key: &str) -> String {
    let all = rt.elements();
    let parent = all
        .iter()
        .position(|e| e.key.as_deref() == Some(key))
        .expect("the plan");
    all.iter()
        .find(|e| e.parent == Some(parent) && e.text.is_some())
        .and_then(|e| e.text.clone())
        .expect("its text")
}
