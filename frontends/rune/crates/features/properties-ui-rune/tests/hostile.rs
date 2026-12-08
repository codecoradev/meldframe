//! Rule U9 on the Properties panel (`packages/web-panels/scripts/hostile-names-e2e.mjs`, the properties checks): a node name that holds
//! a right-to-left override and a zero width space reaches the panel as the app layer made it safe, so none of it is in the tree, and
//! there is no second cleaning helper here: the test goes through `App`, and `meldframe_text` is the oracle of what is hidden.
//! What a person types is sent as typed (the app layer parses and cleans it), and a very long value never widens the panel.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;

const RLO: char = '\u{202e}';
const ZWSP: char = '\u{200b}';

fn file() -> Vec<meldframe_protocol::Node> {
    nodes(
        &json!([
            {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
            {"id": "evil", "type": "rect", "name": format!("He{RLO}ro x{ZWSP}"), "parentId": "root", "x": 1, "y": 2, "w": 30, "h": 40},
            {"id": "blank", "type": "rect", "name": format!("{ZWSP}{RLO}{ZWSP}"), "parentId": "root", "x": 1, "y": 2, "w": 30, "h": 40},
            {"id": "wide", "type": "rect", "name": "w".repeat(256), "parentId": "root", "x": 0, "y": 0, "w": 10, "h": 10}
        ])
        .to_string(),
    )
}

fn assert_clean(rt: &Rt) {
    for e in rt.elements() {
        for s in [&e.text, &e.label, &e.description].into_iter().flatten() {
            assert_eq!(
                meldframe_text::first_hidden(s, true),
                None,
                "{s:?} of {:?} holds a hidden character",
                e.key
            );
        }
    }
    let tree = rt.accessibility_json().to_string();
    // The JSON escapes a hidden character as `\u....`, so a character that got through shows as an escape of the set.
    for needle in ["\\u202e", "\\u200b", "\\u202E", "\\u200B"] {
        assert!(
            !tree.contains(needle),
            "the accessibility tree holds {needle}"
        );
    }
}

#[test]
fn a_hostile_name_is_the_clean_name_of_the_app_layer_in_the_field_and_the_tree() {
    let rt = window(file(), &["evil"], Theme::Dark);
    assert_eq!(shown(&rt, "name"), "Hero x");
    assert_eq!(
        shown(&rt, "name"),
        rt.state.app.state().properties.as_ref().unwrap().name
    );
    assert_clean(&rt);
    // A name that is only hidden characters is empty after the app layer's pass, and the field is empty, not broken.
    let rt = window(file(), &["blank"], Theme::Light);
    assert_clean(&rt);
    assert_eq!(input(&rt, "name").label.as_deref(), Some("Name"));
    assert_eq!(
        shown(&rt, "name"),
        rt.state.app.state().properties.as_ref().unwrap().name
    );
}

#[test]
fn what_is_typed_is_sent_as_typed_and_a_hidden_character_is_the_app_layers_to_deal_with() {
    let mut rt = window(file(), &["evil"], Theme::Dark);
    let typed = format!("A{RLO}B{ZWSP}");
    enter(&mut rt, "name", &typed);
    press_key(&mut rt, Key::Enter);
    let sent = sent_json(&rt);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["entry"]["text"],
        typed.as_str(),
        "the panel does not clean it"
    );
    // Whatever the app layer made of it, the field and the tree show only its safe form.
    assert_eq!(
        shown(&rt, "name"),
        rt.state.app.state().properties.as_ref().unwrap().name
    );
    assert_clean(&rt);
}

#[test]
fn a_name_of_the_longest_length_stays_inside_its_field_and_the_panel_keeps_its_width() {
    let rt = window(file(), &["wide"], Theme::Dark);
    let name = shown(&rt, "name");
    assert_eq!(name.chars().count(), 256);
    let panel = must(&rt, "properties").rect;
    assert_eq!(panel[2], 288.0, "the panel is the inspector's width");
    let boxed = rt
        .elements()
        .into_iter()
        .find(|e| e.path.ends_with("prop-name/box"))
        .unwrap()
        .rect;
    let editor = input(&rt, "name").rect;
    assert!(
        editor[0] + editor[2] <= boxed[0] + boxed[2],
        "the editor is inside the box: {editor:?} in {boxed:?}"
    );
    assert!(
        boxed[0] + boxed[2] <= panel[2],
        "and the box inside the panel"
    );
}

#[test]
fn a_hostile_name_on_a_child_of_a_grid_is_clean_and_a_long_number_in_a_track_keeps_the_panel_width()
{
    let file = nodes(
        &json!([
            {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
            {"id": "g", "type": "frame", "name": format!("Gr{RLO}id{ZWSP}"), "parentId": "root", "x": 0, "y": 0, "w": 400, "h": 300,
             "layout": "grid", "columns": [{"kind": "fixed", "size": 100}]},
            {"id": "evil", "type": "rect", "name": format!("He{RLO}ro x{ZWSP}"), "parentId": "g", "w": 30, "h": 40,
             "cell": {"col": 1, "row": 1}}
        ])
        .to_string(),
    );
    let rt = window(file.clone(), &["evil"], Theme::Dark);
    assert_eq!(shown(&rt, "name"), "Hero x");
    assert!(element(&rt, "section-cell").is_some());
    assert_clean(&rt);
    let mut rt = window(file, &["g"], Theme::Dark);
    assert_clean(&rt);
    // What is typed in a track's size is sent as typed (the app layer parses it), and a very long text stays in the card.
    let typed = format!("1{RLO}{}{ZWSP}", "9".repeat(300));
    enter(&mut rt, "column-0-size", &typed);
    press_key(&mut rt, Key::Enter);
    let sent = sent_json(&rt);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["entry"]["text"], typed.as_str());
    assert_clean(&rt);
    let panel = must(&rt, "properties").rect;
    let editor = input(&rt, "column-0-size").rect;
    assert!(
        editor[0] + editor[2] <= panel[2],
        "the editor is inside the panel: {editor:?} in {panel:?}"
    );
}
