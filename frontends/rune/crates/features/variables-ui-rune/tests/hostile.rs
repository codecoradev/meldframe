//! Rule U9 on the Variables panel: a mode name that holds a right-to-left override or a zero width space reaches the panel as the app layer
//! made it safe, so none of it is in the tree, and there is no cleaning helper here: the test goes through `App`, and `meldframe_text` is the
//! oracle of what is hidden. (A collection and a variable name cannot hold a hidden character in a file that loads: the core holds them to a
//! lowercase path, `tests/golden_names.rs` of `meldframe-app` says so; a mode's name is free text.) What a person types is sent as typed.

mod common;

use common::*;
use meldframe_app::{Action, App};
use meldframe_protocol::Doc;
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;
use variables_ui_rune::keys;

const RLO: char = '\u{202e}';
const ZWSP: char = '\u{200b}';

fn doc() -> Doc {
    let vars = json!({
        "collections": [{"id": "c1", "name": "appearance", "modes": [
            {"id": "m1", "name": format!("Li{RLO}ght{ZWSP}")},
            {"id": "m2", "name": format!("{ZWSP}{RLO}{ZWSP}")},
            {"id": "m3", "name": "w".repeat(256)}]}],
        "variables": [{"id": "round", "collection": "c1", "name": "round", "type": "number",
            "values": {"m1": 4, "m2": 8, "m3": 12}}]
    });
    Doc {
        nodes: nodes(r#"[{"id": "root", "type": "frame", "name": "Page", "pos": "a0"}]"#),
        vars: serde_json::from_value(vars).expect("variables"),
    }
}

fn window_doc(doc: Doc) -> Rt {
    let mut rt = window_with(nodes("[]"), Vec::new(), &[], Theme::Dark);
    rt.update(move |s, _| {
        let mut app = App::with_doc(OWN, "test", 1, doc, 0).expect("the file loads");
        app.dispatch(Action::Connected { now_ms: 0 });
        s.app = app;
        s.ui.sync(s.app.state());
    });
    settle(&mut rt);
    rt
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
    for needle in ["\\u202e", "\\u200b", "\\u202E", "\\u200B"] {
        assert!(
            !tree.contains(needle),
            "the accessibility tree holds {needle}"
        );
    }
}

#[test]
fn a_hostile_mode_name_is_the_clean_name_of_the_app_layer_in_the_switch_and_the_name_of_the_field()
{
    let rt = window_doc(doc());
    assert_clean(&rt);
    let label = |key: &str| must(&rt, key).label.clone();
    assert_eq!(label("modes-m1").as_deref(), Some("Light"));
    assert_eq!(
        label("modes-m2").as_deref(),
        Some("(no name)"),
        "a name that is only hidden characters"
    );
    assert_eq!(
        input(&rt, &keys::value("round", "m1")).label.as_deref(),
        Some("round in Light")
    );
}

#[test]
fn a_mode_of_the_longest_name_stays_inside_the_panel_and_is_a_hit_area() {
    let rt = window_doc(doc());
    let panel = must(&rt, "variables").rect;
    for id in ["m1", "m2", "m3"] {
        let r = must(&rt, &format!("modes-{id}")).rect;
        assert!(
            r[0] + r[2] <= panel[0] + panel[2] + 0.5,
            "{id}: {r:?} in {panel:?}"
        );
        assert!(
            r[2] >= meldframe_ui_rune::bound::size::CONTROL_SM
                && r[3] >= meldframe_ui_rune::bound::size::CONTROL_SM
        );
    }
}

/// A collection holds up to 16 modes (`E_TOO_MANY_ENTRIES`): the switch of the panel wraps onto new lines, and no mode is under a hit area
/// of 24 by 24 or outside the card, whatever its name says.
#[test]
fn sixteen_modes_wrap_in_the_panel_and_none_is_under_a_hit_area_or_outside_the_card() {
    let modes: Vec<_> = (0..16)
        .map(|i| json!({"id": format!("m{i}"), "name": if i == 7 { "w".repeat(256) } else { format!("{}", char::from(b'a' + i as u8)) }}))
        .collect();
    let values: serde_json::Map<_, _> = (0..16).map(|i| (format!("m{i}"), json!(i))).collect();
    let vars = json!({
        "collections": [{"id": "c1", "name": "appearance", "modes": modes}],
        "variables": [{"id": "round", "collection": "c1", "name": "round", "type": "number", "values": values}]
    });
    let rt = window_doc(Doc {
        nodes: nodes(r#"[{"id": "root", "type": "frame", "name": "Page", "pos": "a0"}]"#),
        vars: serde_json::from_value(vars).expect("variables"),
    });
    let panel = must(&rt, "variables").rect;
    let mut lines = std::collections::BTreeSet::new();
    for i in 0..16 {
        let r = must(&rt, &format!("modes-m{i}")).rect;
        assert!(
            r[0] + r[2] <= panel[0] + panel[2] + 0.5,
            "m{i}: {r:?} in {panel:?}"
        );
        assert!(
            r[2] >= meldframe_ui_rune::bound::size::CONTROL_SM
                && r[3] >= meldframe_ui_rune::bound::size::CONTROL_SM,
            "m{i}: {r:?}"
        );
        lines.insert((r[1] * 10.0) as i32);
    }
    assert!(lines.len() > 1, "the switch wrapped: {lines:?}");
}

#[test]
fn what_is_typed_is_sent_as_typed_and_the_app_layer_decides_and_the_tree_stays_clean() {
    let mut rt = window_doc(doc());
    let field = keys::value("round", "m1");
    let typed = format!("{RLO}9{ZWSP}");
    enter(&mut rt, &field, &typed);
    press_key(&mut rt, Key::Enter);
    let sent = sent_json(&rt);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["entry"]["text"],
        typed.as_str(),
        "the panel does not clean it"
    );
    assert_clean(&rt);
}
