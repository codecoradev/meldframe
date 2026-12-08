//! The Layers panel on the rows of the app layer, with no window: what a row shows and sends, the disclosure, the selection,
//! the actor and the empty file, and the names and sizes of its controls from the element tree and the accessibility tree.

mod common;

use common::{FILE, OWN, act, element, nodes, press, rect, row_keys, text, window};
use meldframe_app::Action;
use meldframe_ui_rune::bound::{Colour, Effect, Theme, colour, effect};
use std::collections::BTreeMap;

/// The keys the rows of the app layer's list should have in the tree, in its order.
fn app_rows(rt: &common::Rt) -> Vec<String> {
    rt.state
        .app
        .state()
        .layers
        .iter()
        .map(|r| format!("layer-{}", r.id))
        .collect()
}

fn attribute(rt: &mut common::Rt, pairs: &[(&str, &str)]) {
    let actors: BTreeMap<String, String> = pairs
        .iter()
        .map(|(id, a)| ((*id).to_owned(), (*a).to_owned()))
        .collect();
    act(rt, Action::Attribute { actors });
}

#[test]
fn the_rows_are_the_app_layers_in_its_order_with_its_names() {
    let rt = window(nodes(FILE));
    assert_eq!(app_rows(&rt).len(), 5);
    assert_eq!(row_keys(&rt), app_rows(&rt));
    for r in &rt.state.app.state().layers {
        assert_eq!(
            text(&rt, &format!("name-{}", r.id)).as_deref(),
            Some(r.name.as_str())
        );
        assert_eq!(
            element(&rt, &format!("pick-{}", r.id)).unwrap().label,
            Some(r.name.clone())
        );
    }
}

#[test]
fn a_level_is_indented_by_one_step_of_the_space_scale() {
    let rt = window(nodes(FILE));
    let x = |id: &str| rect(&rt, &format!("name-{id}"))[0];
    // root is on the page, f1 and t1 are in it, r1 and e1 are in f1: 24 points a level.
    assert_eq!(x("f1") - x("root"), 24.0);
    assert_eq!(x("t1") - x("root"), 24.0);
    assert_eq!(x("r1") - x("f1"), 24.0);
    assert_eq!(x("e1"), x("r1"));
}

#[test]
fn a_press_on_a_row_selects_the_node_and_the_row_is_filled() {
    let mut rt = window(nodes(FILE));
    let fill = |rt: &common::Rt, id: &str| element(rt, &format!("layer-{id}")).unwrap().fill.hex();
    let none = fill(&rt, "r1");
    press(&mut rt, "pick-r1");
    assert_eq!(rt.state.app.state().selection, ["r1"]);
    assert_eq!(
        fill(&rt, "r1"),
        effect(Theme::Dark, Effect::SelectionBg).hex()
    );
    assert_eq!(fill(&rt, "e1"), none, "another row is not filled");
    press(&mut rt, "pick-e1");
    assert_eq!(rt.state.app.state().selection, ["e1"], "a press replaces");
    assert_eq!(fill(&rt, "r1"), none);
}

#[test]
fn a_selection_made_elsewhere_shows_on_its_row() {
    let mut rt = window(nodes(FILE));
    act(
        &mut rt,
        Action::Select {
            ids: vec!["t1".into(), "r1".into()],
        },
    );
    let selected: Vec<_> = rt
        .state
        .app
        .state()
        .layers
        .iter()
        .filter(|r| r.selected)
        .map(|r| r.id.clone())
        .collect();
    assert_eq!(selected.len(), 2);
    for id in selected {
        let e = element(&rt, &format!("layer-{id}")).unwrap();
        assert_eq!(e.fill.hex(), effect(Theme::Dark, Effect::SelectionBg).hex());
        assert!(
            element(&rt, &format!("pick-{id}")).unwrap().item_selected,
            "{id}: its button is the selected item"
        );
    }
}

#[test]
fn the_disclosure_folds_and_unfolds_the_children_and_selects_nothing() {
    let mut rt = window(nodes(FILE));
    assert!(element(&rt, "layer-r1").is_some());
    press(&mut rt, "fold-f1");
    assert!(rt.state.app.state().panels.collapsed.contains(&"f1".into()));
    assert!(element(&rt, "layer-r1").is_none() && element(&rt, "layer-e1").is_none());
    assert!(
        element(&rt, "layer-f1").is_some(),
        "the folded node keeps its row"
    );
    assert!(rt.state.app.state().selection.is_empty(), "no selection");
    assert_eq!(
        element(&rt, "fold-f1").unwrap().label.as_deref(),
        Some("Expand Card")
    );
    // The glyph says which way it goes: `v` while the children are shown, `>` when they are folded.
    let glyph = |rt: &common::Rt| {
        rt.elements()
            .into_iter()
            .find(|e| e.path.starts_with(&element(rt, "fold-f1").unwrap().path) && e.text.is_some())
            .and_then(|e| e.text)
    };
    assert_eq!(glyph(&rt).as_deref(), Some(">"));
    press(&mut rt, "fold-f1");
    assert_eq!(glyph(&rt).as_deref(), Some("v"));
    assert!(element(&rt, "layer-r1").is_some());
    assert_eq!(
        element(&rt, "fold-f1").unwrap().label.as_deref(),
        Some("Collapse Card")
    );
}

#[test]
fn only_a_node_with_children_has_a_disclosure() {
    let rt = window(nodes(FILE));
    for r in &rt.state.app.state().layers {
        assert_eq!(
            element(&rt, &format!("fold-{}", r.id)).is_some(),
            r.has_children,
            "{}",
            r.id
        );
    }
}

#[test]
fn a_file_with_no_node_says_nothing_is_here_yet() {
    let rt = window(Vec::new());
    assert_eq!(
        text(&rt, "layers-empty").as_deref(),
        Some("Nothing here yet.")
    );
    assert!(row_keys(&rt).is_empty());
    // And a file with nodes does not say it.
    assert!(element(&window(nodes(FILE)), "layers-empty").is_none());
}

#[test]
fn another_actors_change_shows_its_name_and_the_dot_of_its_tone_and_your_own_shows_none() {
    let mut rt = window(nodes(FILE));
    attribute(&mut rt, &[("r1", "agent:claude"), ("t1", OWN)]);
    let view = rt
        .state
        .app
        .state()
        .layers
        .iter()
        .find(|r| r.id == "r1")
        .and_then(|r| r.actor.clone())
        .expect("the app layer gives the row an actor");
    assert_eq!(text(&rt, "actor-name-r1").as_deref(), Some("claude"));
    let dot = |rt: &common::Rt, id: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("actor-dot") && e.path.contains(id))
    };
    let tone = match view.tone {
        meldframe_app_model::ActorTone::Person => Colour::Person,
        meldframe_app_model::ActorTone::Agent1 => Colour::Agent1,
        meldframe_app_model::ActorTone::Agent2 => Colour::Agent2,
        meldframe_app_model::ActorTone::Agent3 => Colour::Agent3,
    };
    assert_eq!(
        dot(&rt, "actor-r1").unwrap().fill.hex(),
        colour(Theme::Dark, tone).hex()
    );
    assert!(
        element(&rt, "actor-t1").is_none(),
        "your own change has no label"
    );
    assert!(element(&rt, "actor-f1").is_none(), "nobody changed it");
    let description = rt.accessibility_json().to_string();
    assert!(description.contains("Last changed by claude"));
}

#[test]
fn every_control_has_a_name_and_a_hit_area_of_24_points_or_more_and_the_keyboard_goes_down_the_rows()
 {
    let mut rt = window(nodes(FILE));
    let tree = rt.accessibility_tree();
    let controls: Vec<_> = rt.elements().into_iter().filter(|e| e.focusable).collect();
    // Five rows and two disclosures (root and f1 have children).
    assert_eq!(controls.len(), 5 + 2);
    for c in &controls {
        let key = c.key.as_deref().expect("a key");
        assert!(
            c.rect[2] >= 24.0 && c.rect[3] >= 24.0,
            "{key}: {:?}",
            c.rect
        );
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not in the accessibility tree"));
        assert!(node.label().is_some_and(|l| !l.trim().is_empty()), "{key}");
    }
    // The list and its items are named, and every control is a button.
    assert_eq!(element(&rt, "layer-list").unwrap().role, "list");
    assert_eq!(
        element(&rt, "layer-list").unwrap().label.as_deref(),
        Some("Layers")
    );
    assert!(controls.iter().all(|c| c.role == "button"));
    // Tab visits a disclosure and then its row, then the next, as the web copy's buttons are in order.
    let want: Vec<String> = rt
        .state
        .app
        .state()
        .layers
        .iter()
        .flat_map(|r| {
            let mut v = Vec::new();
            if r.has_children {
                v.push(format!("fold-{}", r.id));
            }
            v.push(format!("pick-{}", r.id));
            v
        })
        .collect();
    let mut seen = Vec::new();
    for _ in 0..want.len() {
        rt.key(rune::edit::KeyEvent {
            key: rune::edit::Key::Tab,
            mods: rune::edit::Mods::default(),
        });
        common::settle(&mut rt);
        let on = rt
            .elements()
            .into_iter()
            .find(|e| e.focused)
            .expect("a focus");
        assert!(on.focus_visible);
        seen.push(on.key.unwrap());
    }
    assert_eq!(seen, want);
}

/// Tab to the control keyed `key` from the start of the list, as a person does.
fn tab_to(rt: &mut common::Rt, key: &str) {
    for _ in 0..20 {
        rt.key(rune::edit::KeyEvent {
            key: rune::edit::Key::Tab,
            mods: rune::edit::Mods::default(),
        });
        common::settle(rt);
        if rt
            .elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some(key))
        {
            return;
        }
    }
    panic!("Tab never reached {key}");
}

fn key(rt: &mut common::Rt, key: rune::edit::Key) {
    rt.key(rune::edit::KeyEvent {
        key,
        mods: rune::edit::Mods::default(),
    });
    common::settle(rt);
}

#[test]
fn space_on_a_focused_disclosure_folds_the_node_and_on_a_focused_row_selects_it() {
    let mut rt = window(nodes(FILE));
    tab_to(&mut rt, "fold-f1");
    key(&mut rt, rune::edit::Key::Text(" ".into()));
    assert!(rt.state.app.state().panels.collapsed.contains(&"f1".into()));
    assert!(element(&rt, "layer-r1").is_none(), "the children are gone");
    assert!(rt.state.app.state().selection.is_empty());
    tab_to(&mut rt, "pick-t1");
    key(&mut rt, rune::edit::Key::Text(" ".into()));
    assert_eq!(rt.state.app.state().selection, ["t1"]);
}

#[test]
fn enter_presses_a_focused_row_and_a_focused_disclosure_as_space_does() {
    // Rune presses a focused control with Space and gives Return to the window's default button; the row and the disclosure ask for
    // Return too (`El::press_on_return`), as the web page's buttons answer it. The Tab stops are the same as before.
    let mut rt = window(nodes(FILE));
    tab_to(&mut rt, "pick-r1");
    key(&mut rt, rune::edit::Key::Enter);
    assert_eq!(rt.state.app.state().selection, ["r1"]);
    tab_to(&mut rt, "fold-f1");
    key(&mut rt, rune::edit::Key::Enter);
    assert!(!rt.state.app.state().panels.collapsed.is_empty());
}

#[test]
fn a_disclosure_says_whether_its_node_is_expanded_to_the_accessibility_tree() {
    let mut rt = window(nodes(FILE));
    let expanded = |rt: &common::Rt| {
        let tree = rt.accessibility_tree();
        tree.nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some("fold-f1"))
            .and_then(|(_, n)| n.is_expanded())
    };
    assert_eq!(expanded(&rt), Some(true));
    press(&mut rt, "fold-f1");
    assert_eq!(expanded(&rt), Some(false));
}
