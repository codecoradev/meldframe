//! The Layers panel through the editor root's window (E8.3.12, the Rune counterpart of `packages/web-panels/scripts/layers-e2e.mjs`):
//! the rows list the nodes with the children front first, indented under their parent, in a list named Layers, a press selects a row
//! and the Properties panel shows the node, Shift adds a row to the selection and a plain press replaces it, the keyboard reaches a
//! row (Return and Space both select it, as the web script's Enter does), the disclosure folds and unfolds with the label
//! it has for each state, and what comes from outside shows in the rows (a rename, a node that arrives, and who changed a node, with
//! none for a node of this window). The crate's own rules are `layers-ui-rune`'s `panel.rs`; the windowed list is `layers_window.rs`.
//! Headless on Linux, the real app layer; no macOS window, no screen reader. The web script's React chunk and page-error checks have
//! no Rune twin: there is no chunk to block and no page to throw.

use meldframe_app::Action;
use meldframe_protocol::{Command, Node, NodePatch};
use rune::{Key, Mods, PhysicalInput};
use std::collections::BTreeMap;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

/// A frame with two children added in the order Alpha, Beta, as the web script adds them.
fn file() -> Vec<Node> {
    serde_json::from_value(serde_json::json!([
        {"id": "lf", "type": "frame", "name": "Frame", "x": 0, "y": 0, "w": 400, "h": 300, "fill": "#ffffff"},
        {"id": "one", "type": "rect", "name": "Alpha", "parentId": "lf", "x": 10, "y": 10, "w": 80, "h": 60, "fill": "#335577"},
        {"id": "two", "type": "ellipse", "name": "Beta", "parentId": "lf", "x": 100, "y": 10, "w": 80, "h": 60, "fill": "#775533"}
    ]))
    .expect("the nodes parse")
}

fn opened() -> Rt {
    window_with(file(), &[])
}

fn selection(rt: &Rt) -> Vec<String> {
    let mut ids = rt.state.app().state().selection.clone();
    ids.sort();
    ids
}

/// The ids of the rows of the list, top to bottom.
fn listed(rt: &Rt) -> Vec<String> {
    let mut rows: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("layer-") && k != "layer-list")
                && !e.exiting
        })
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter()
        .filter_map(|e| e.key)
        .map(|k| k.trim_start_matches("layer-").to_owned())
        .collect()
}

/// A press with Shift held, as the window delivers it: the modifier, then the press.
fn shift_press(rt: &mut Rt, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    rt.physical_input(PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    settle(rt);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    settle(rt);
}

#[test]
fn the_rows_are_named_indented_under_their_parent_and_the_children_come_front_first() {
    let rt = opened();
    assert_eq!(
        listed(&rt),
        ["lf", "two", "one"],
        "the frame first, then its children, the front one first"
    );
    for (id, name) in [("lf", "Frame"), ("one", "Alpha"), ("two", "Beta")] {
        assert_eq!(must(&rt, &format!("name-{id}")).text.as_deref(), Some(name));
        assert_eq!(
            must(&rt, &format!("pick-{id}")).label.as_deref(),
            Some(name)
        );
    }
    assert!(
        must(&rt, "name-one").rect[0] > must(&rt, "name-lf").rect[0],
        "a child is indented"
    );
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("\"name\":\"Layers\""),
        "the list is named by its title"
    );
    assert_eq!(
        must(&rt, "fold-lf").label.as_deref(),
        Some("Collapse Frame"),
        "the parent's disclosure says what it does to which node"
    );
    assert!(
        element(&rt, "fold-one").is_none(),
        "a leaf has no disclosure"
    );
}

#[test]
fn a_press_selects_a_row_and_the_properties_show_it_and_shift_adds_a_row_and_a_plain_press_replaces()
 {
    let mut rt = opened();
    click(&mut rt, "pick-one");
    assert_eq!(selection(&rt), ["one"]);
    assert_eq!(
        shown(&rt, "prop-name"),
        "Alpha",
        "the Properties panel shows the node"
    );
    shift_press(&mut rt, "pick-two");
    assert_eq!(selection(&rt), ["one", "two"], "Shift adds the row");
    shift_press(&mut rt, "pick-two");
    assert_eq!(selection(&rt), ["one"], "and takes it out again");
    shift_press(&mut rt, "pick-two");
    click(&mut rt, "pick-two");
    assert_eq!(
        selection(&rt),
        ["two"],
        "a plain press replaces the selection"
    );
    assert_eq!(shown(&rt, "prop-name"), "Beta");
}

/// The web script presses Enter on a focused row. Rune presses a focused control with Space and gives Return to the window's default
/// button, so the row asks for Return too (`El::press_on_return`), as every kit button does; the Tab stops are the same.
#[test]
fn the_keyboard_reaches_a_row_and_enter_and_space_both_select_it_and_enter_folds_with_the_disclosure()
 {
    let mut rt = opened();
    tab_to(&mut rt, "pick-one");
    press(&mut rt, Key::Enter);
    assert_eq!(selection(&rt), ["one"], "Enter selects the focused row");
    tab_to(&mut rt, "pick-two");
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(selection(&rt), ["two"], "Space replaces the selection");
    press(&mut rt, Key::Enter);
    assert_eq!(
        selection(&rt),
        ["two"],
        "Enter on the same row again keeps it"
    );
    // Enter on the disclosure of a parent folds it, as a click does.
    tab_to(&mut rt, "fold-lf");
    press(&mut rt, Key::Enter);
    assert_eq!(
        listed(&rt),
        ["lf"],
        "Enter on the disclosure folded the parent"
    );
    // No plain key typed on a row reaches the canvas (the card keeps it, see parity_editor_keys.rs).
    assert!(ops(&rt).is_empty(), "no op went out: {:?}", ops(&rt));
}

#[test]
fn the_disclosure_folds_a_parent_and_hides_its_children_and_unfolds_them_again_with_its_label() {
    let mut rt = opened();
    click(&mut rt, "fold-lf");
    assert_eq!(listed(&rt), ["lf"], "the children go");
    assert_eq!(must(&rt, "fold-lf").label.as_deref(), Some("Expand Frame"));
    assert!(selection(&rt).is_empty(), "folding selects nothing");
    click(&mut rt, "fold-lf");
    assert_eq!(listed(&rt), ["lf", "two", "one"], "the children are back");
    assert_eq!(
        must(&rt, "fold-lf").label.as_deref(),
        Some("Collapse Frame")
    );
}

#[test]
fn a_rename_and_a_node_that_arrive_from_outside_show_in_the_rows() {
    let mut rt = opened();
    let rename = patch(
        "one",
        NodePatch {
            name: Some("Alpha renamed".into()),
            ..NodePatch::default()
        },
    );
    act(&mut rt, vec![from_another_actor(1, rename)]);
    assert_eq!(
        must(&rt, "name-one").text.as_deref(),
        Some("Alpha renamed"),
        "the new name"
    );
    let late: Node = serde_json::from_value(serde_json::json!({
        "id": "late", "type": "text", "name": "Late", "parentId": "lf", "x": 10, "y": 100, "w": 120, "h": 30,
        "text": "Hello", "fontSize": 16, "fill": "#ffffff"
    }))
    .expect("a node");
    act(
        &mut rt,
        vec![from_another_actor(
            2,
            Command::AddNode {
                node: late,
                index: None,
            },
        )],
    );
    assert_eq!(
        listed(&rt),
        ["lf", "late", "two", "one"],
        "the new row is in front of its siblings"
    );
    assert_eq!(must(&rt, "name-late").text.as_deref(), Some("Late"));
}

#[test]
fn a_node_changed_by_another_actor_shows_who_and_a_node_of_this_window_does_not() {
    let mut rt = opened();
    // The window's own actor is the one its state edits as, which the network half takes from the environment.
    let own = rt.state.actor().to_owned();
    let actors: BTreeMap<String, String> = [
        ("two".to_owned(), "agent:claude".to_owned()),
        ("one".to_owned(), own),
    ]
    .into();
    rt.update(|s, _| s.act(Action::Attribute { actors }));
    settle(&mut rt);
    assert!(
        element(&rt, "actor-two").is_some(),
        "the row names the actor"
    );
    assert_eq!(text_of(&rt, "actor-name-two").as_deref(), Some("claude"));
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Last changed by claude"),
        "and says so to the accessibility tree"
    );
    assert!(
        element(&rt, "actor-one").is_none(),
        "a node of this window has no marker"
    );
    assert!(
        element(&rt, "actor-lf").is_none(),
        "nobody changed the frame"
    );
}

fn text_of(rt: &Rt, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}
