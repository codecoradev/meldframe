//! Rule U9 on the Layers panel (`packages/web-panels/scripts/hostile-names-e2e.mjs`, the Layers checks): an agent writes node
//! names that hold a right-to-left override and a zero width space, and an actor with a character outside the BMP. The panel
//! draws the row from what the app layer made safe, so none of it reaches the tree, and a name is capped where the app layer
//! caps it. There is no second cleaning helper here: the test goes through `App`.

mod common;

use common::{act, element, nodes, rect, text, window};
use meldframe_app::Action;
use meldframe_app_model::{ActorTone, ActorView};
use meldframe_ui_rune::bound::{Colour, Theme, colour};
use std::collections::BTreeMap;

/// What a screen must never show: the controls and the bidirectional and zero-width characters of the hostile names.
fn hidden(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c,
            '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{2800}' | '\u{3164}' | '\u{feff}')
            || c.is_control()
    })
}

const RLO: char = '\u{202e}';
const ZWSP: char = '\u{200b}';

fn hostile_file() -> Vec<meldframe_protocol::Node> {
    // The longest name the core takes (256): a longer one is refused when the file loads, so it never reaches a row.
    let long = "a".repeat(256);
    let json = serde_json::json!([
        {"id": "hero", "type": "frame", "name": format!("He{RLO}ro x{ZWSP}"), "x": 0, "y": 0, "w": 480, "h": 260},
        {"id": "title", "type": "text", "name": format!("Ti{ZWSP}tle x{RLO}"), "parentId": "hero", "x": 32, "y": 32, "w": 300, "h": 40, "text": "Hello"},
        {"id": "blank", "type": "rect", "name": format!("{ZWSP}{RLO}{ZWSP}"), "x": 500, "y": 0, "w": 10, "h": 10},
        {"id": "long", "type": "rect", "name": long, "x": 600, "y": 0, "w": 10, "h": 10}
    ]);
    nodes(&json.to_string())
}

#[test]
fn a_hostile_name_is_drawn_clean_in_the_row_the_label_and_the_description() {
    let mut rt = window(hostile_file());
    let agent = format!("agent:{}x", '\u{1F300}');
    let actors: BTreeMap<String, String> = [("hero".to_owned(), agent.clone())].into();
    act(&mut rt, Action::Attribute { actors });
    // The name as the web check expects it: the hidden characters gone and nothing else changed.
    assert_eq!(text(&rt, "name-hero").as_deref(), Some("Hero x"));
    assert_eq!(text(&rt, "name-title").as_deref(), Some("Title x"));
    assert_eq!(
        element(&rt, "pick-hero").unwrap().label.as_deref(),
        Some("Hero x")
    );
    // Nothing in the tree, in any text, label or description, holds a hidden character.
    for e in rt.elements() {
        for s in [&e.text, &e.label, &e.description].into_iter().flatten() {
            assert!(
                !hidden(s),
                "{:?} of {:?} holds a hidden character",
                s,
                e.key
            );
        }
    }
    assert!(!hidden(
        &rt.accessibility_json().to_string().replace("\\n", "")
    ));
}

#[test]
fn the_actor_is_the_clean_name_of_the_agent_with_the_tone_of_the_app_layer() {
    let mut rt = window(hostile_file());
    let agent = format!("agent:{}x", '\u{1F300}');
    let actors: BTreeMap<String, String> = [("hero".to_owned(), agent.clone())].into();
    act(&mut rt, Action::Attribute { actors });
    assert_eq!(
        text(&rt, "actor-name-hero").as_deref(),
        Some(format!("{}x", '\u{1F300}').as_str())
    );
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains(&format!("Last changed by {}x", '\u{1F300}'))
    );
    // The tone is the app layer's answer for the actor, and the dot wears its colour: one actor, one colour, here and in the lane.
    let tone = ActorView::of(&agent).tone;
    assert!(matches!(
        tone,
        ActorTone::Agent1 | ActorTone::Agent2 | ActorTone::Agent3
    ));
    let role = match tone {
        ActorTone::Agent1 => Colour::Agent1,
        ActorTone::Agent2 => Colour::Agent2,
        _ => Colour::Agent3,
    };
    let dot = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("actor-dot"))
        .expect("the dot");
    assert_eq!(dot.fill.hex(), colour(Theme::Dark, role).hex());
}

#[test]
fn a_name_with_nothing_left_is_worded_and_a_long_one_is_cut_where_it_enters() {
    let rt = window(hostile_file());
    assert_eq!(text(&rt, "name-blank").as_deref(), Some("(no name)"));
    assert_eq!(
        element(&rt, "pick-blank").unwrap().label.as_deref(),
        Some("(no name)")
    );
    let long = text(&rt, "name-long").expect("the long name");
    assert_eq!(
        long.chars().count(),
        256,
        "the whole name, as the app layer gave it"
    );
    // The row is one line: the text is cut by its style (truncate), so it ends inside its button, which ends inside the panel,
    // however wide the 256 characters are on one line.
    let (name, pick) = (rect(&rt, "name-long"), rect(&rt, "pick-long"));
    assert!(name[2] > 0.0, "the name is drawn");
    assert!(
        name[0] + name[2] <= pick[0] + pick[2] + 0.01,
        "the name {name:?} runs out of its button {pick:?}"
    );
    assert!(pick[0] + pick[2] <= 260.0, "the button is inside the panel");
    assert_eq!(rect(&rt, "pick-long")[3], rect(&rt, "pick-blank")[3]);
}
