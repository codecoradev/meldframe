//! The element tree of the bar and of both screens in every state, in both themes, as goldens (`tests/golden/<state>.<theme>.json`).
//! `MELDFRAME_UPDATE_GOLDEN=1` writes them and the diff is read. Byte stable across two runs (the second test).

mod common;

use common::states::states;
use common::*;
use meldframe_ui_rune::bound::Theme;

fn name(state: &str, theme: Theme) -> String {
    let t = if theme == Theme::Dark {
        "dark"
    } else {
        "light"
    };
    format!("{state}.{t}")
}

#[test]
fn every_state_matches_its_golden_in_both_themes() {
    for theme in [Theme::Dark, Theme::Light] {
        for (state, rt) in states(theme) {
            golden(&name(state, theme), &rt);
        }
    }
}

#[test]
fn the_tree_is_the_same_twice() {
    let dump = |theme| {
        states(theme)
            .iter()
            .map(|(_, rt)| {
                serde_json::to_string(&meldframe_ui_rune::gallery::dump(rt)).expect("json")
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(dump(Theme::Dark), dump(Theme::Dark));
}
