//! Hostile text through the real app layer: a grant label, an actor and a file name with U+202E, U+200B and a character outside the BMP
//! (what an agent or a provider could send). The app layer makes the text safe where it enters (rule U9); the screens draw what it
//! gives and neither clean nor trust it again, so no text, label or description on either screen holds a hidden or direction character,
//! and the character outside the BMP arrives whole.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

const RLO: char = '\u{202e}';
const ZWSP: char = '\u{200b}';
const OUTSIDE: char = '\u{1f300}';

fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{feff}')
}

fn everything(rt: &Rt) -> Vec<String> {
    rt.elements()
        .into_iter()
        .flat_map(|e| [e.text, e.label, e.description, e.key])
        .flatten()
        .collect()
}

fn assert_clean(rt: &Rt) {
    for t in everything(rt) {
        assert!(
            !t.chars().any(hidden),
            "a hidden character is on the screen: {t:?}"
        );
    }
    let json = rt.accessibility_json().to_string();
    assert!(
        !json.contains(RLO) && !json.contains(ZWSP),
        "and in the accessibility tree"
    );
}

#[test]
fn a_hostile_label_and_actor_reach_the_agents_screen_clean() {
    let mut rt = window(Theme::Dark);
    let mut g = grant(
        1,
        &format!("Agent{RLO}evil{ZWSP}name {OUTSIDE}x"),
        "pending",
        &["read"],
        T,
    );
    g["actor"] = json!(format!("agent:{OUTSIDE}x{RLO}y"));
    agents_with(&mut rt, vec![g]);
    rest(&mut rt);
    assert_clean(&rt);
    let label = text(&rt, &access_ui_rune::keys::grant("label", &gid(1))).expect("the label");
    assert!(
        label.contains(OUTSIDE),
        "the character outside the BMP is kept whole: {label:?}"
    );
    assert!(label.contains("evil"), "{label:?}");
}

#[test]
fn a_hostile_actor_file_and_node_reach_the_approvals_screen_clean() {
    let mut rt = window(Theme::Dark);
    let mut a = approval(
        1,
        &format!("agent:{OUTSIDE}x{RLO}y"),
        &format!("file{ZWSP}{RLO}_dev"),
        T - MIN,
        T + 5 * MIN,
    );
    a["nodeId"] = json!(format!("n{RLO}1{ZWSP}"));
    approvals_with(&mut rt, vec![a]);
    rest(&mut rt);
    assert_clean(&rt);
    let who = text(&rt, &access_ui_rune::keys::approval("who", &aid(1))).expect("who");
    assert!(who.contains("file_dev") || who.contains("file"), "{who:?}");
}

#[test]
fn a_very_long_label_stays_in_its_row() {
    let mut rt = window(Theme::Dark);
    agents_with(
        &mut rt,
        vec![grant(1, &"W".repeat(400), "pending", &["read"], T)],
    );
    rest(&mut rt);
    let row = rect(&rt, &access_ui_rune::keys::grant("grant", &gid(1)));
    let label = rect(&rt, &access_ui_rune::keys::grant("label", &gid(1)));
    assert!(
        label[0] + label[2] <= row[0] + row[2] + 0.5,
        "the label is inside its row"
    );
}
