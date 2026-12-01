//! Names, roles, hit areas and the Tab order of the panel, in both themes and the states that have goldens: every control that takes the focus
//! has a name, a role and a hit area of 24 by 24 points or more, and Tab visits them in the order of the page.

mod common;

use common::states::states;
use common::*;
use meldframe_ui_rune::bound::{Theme, size};

#[test]
fn every_control_that_takes_the_focus_has_a_name_a_role_and_a_hit_area_of_24_or_more_in_every_state()
 {
    let mut checked = 0;
    for theme in Theme::ALL {
        for (name, rt) in states(theme) {
            let all = rt.elements();
            for e in all.iter().filter(|e| e.focusable) {
                let what = format!("{name}: {:?} {}", e.key, e.path);
                assert!(!e.role.is_empty(), "{what}: a role");
                assert!(
                    e.label.as_deref().is_some_and(|l| !l.trim().is_empty()),
                    "{what}: a name"
                );
                // The hit area of a field is its box, not the editor inside it.
                let hit = if e.role == "textbox" {
                    all.iter()
                        .filter(|b| {
                            b.key.as_deref() == Some("box")
                                && e.path.starts_with(&format!("{}/", b.path))
                        })
                        .max_by_key(|b| b.path.len())
                        .unwrap_or(e)
                } else {
                    e
                };
                assert!(
                    hit.rect[2] >= size::CONTROL_SM && hit.rect[3] >= size::CONTROL_SM,
                    "{what}: {:?}",
                    hit.rect
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "the scan found the controls: {checked}");
}

/// The names of the controls Tab visits, from the first until it comes round.
fn order(rt: &mut Rt) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..80 {
        press_key(rt, rune::Key::Tab);
        let name = focused(rt).and_then(|e| e.label).unwrap_or_default();
        if seen.first() == Some(&name) {
            break;
        }
        seen.push(name);
    }
    seen
}

#[test]
fn tab_visits_the_search_the_three_buttons_the_chosen_mode_and_then_each_row_in_order() {
    let mut rt = window(Theme::Dark);
    let seen = order(&mut rt);
    assert_eq!(
        seen,
        [
            "Search variables",
            "Manage",
            "Import variables",
            "Export variables",
            "Light",
            "bg in Light",
            "ink in Light",
            "accent in Light",
            "round in Light",
            "fade in Light",
            "gap in default",
        ]
    );
    // With a node selected each row has its bind buttons after its field, in the order of the fields.
    let mut rt = window_with(nodes(FILE), variables(), &["r1"], Theme::Dark);
    let seen = order(&mut rt);
    assert_eq!(
        seen[5..],
        [
            "bg in Light",
            "Fill",
            "ink in Light",
            "Fill",
            "accent in Light",
            "Fill",
            "round in Light",
            "Radius",
            "Opacity",
            "fade in Light",
            "Radius",
            "Opacity",
            "gap in default",
            "Radius",
            "Opacity",
        ]
    );
}

#[test]
fn a_value_field_is_a_dense_field_so_that_a_row_is_as_high_as_a_control() {
    let rt = window(Theme::Dark);
    for id in ["bg", "ink", "accent"] {
        let r = must(&rt, &variables_ui_rune::keys::value(id, "light")).rect;
        assert_eq!(r[3], size::CONTROL_MD, "{id}");
    }
}
