//! The panel over the real app layer: what it draws from what the server says, with the hostile names scenario of
//! `packages/web-panels/scripts/hostile-names-e2e.mjs` (U+202E, U+200B, an actor outside the BMP, a long note) and the questions the app
//! layer holds. The texts are made safe once, where they enter the app layer (rule U9: `meldframe-activity`'s `Note::clean`, the strict
//! profile for an actor, `meldframe_text::label` for a node name and a label); there is no second helper here, and the test is that the
//! tree and the accessibility tree never hold what the app layer cut.

mod common;

use common::avoided::assert_none_avoided;
use common::live::*;
use common::*;
use meldframe_app_model::{CheckpointKind, CheckpointRow, Confirm};
use meldframe_ui_rune::bound::Theme;
use rune::Key;

const RLO: char = '\u{202e}';
const ZWSP: char = '\u{200b}';
const SWIRL: char = '\u{1F300}';

/// What a screen must never show: the controls and the bidirectional and zero-width characters of the hostile names.
fn hidden(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c, '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{feff}')
            || (c.is_control() && c != '\n')
    })
}

fn hostile() -> LiveRt {
    hostile_in(Theme::Dark)
}

fn hostile_in(theme: Theme) -> LiveRt {
    let mut rt = live(theme);
    let agent = format!("agent:{SWIRL}x");
    let long = format!(
        "He{RLO}ro moved{ZWSP}\nline two\nline three\nline four\nline five\n{}",
        "w".repeat(600)
    );
    let mut h3 = header(3, "agent:claude", "b3", Some(&long));
    h3.reviewed_by = Some(format!("person:b{ZWSP}ob"));
    h3.reviewed_at_ms = Some(1_700_000_000_000);
    tell(
        &mut rt,
        page(
            vec![
                header(1, &agent, "h1", Some("Hostile names.")),
                header(2, &format!("agent:ev{RLO}il"), "e1", Some("never shown")),
                h3,
            ],
            3,
            true,
        ),
    );
    tell(
        &mut rt,
        checkpoints(
            vec![CheckpointRow {
                n: 1,
                seq: 9,
                kind: CheckpointKind::Manual,
                label: Some(format!("Be{RLO}fo{ZWSP}re")),
                about: None,
                by: Some(agent),
                at_ms: 1_700_000_000_000,
            }],
            true,
        ),
    );
    rt
}

#[test]
fn a_hostile_name_reaches_the_panel_clean_or_not_at_all() {
    let mut rt = hostile();
    // The astral actor is a lane named by its clean name, the one with the override in its name never made a row.
    let names = |rt: &LiveRt| -> Vec<String> {
        let lanes = &rt.state.app.state().activity.lanes;
        lanes
            .iter()
            .filter_map(|l| text(rt, &lk("lane-name", &l.actor)))
            .collect()
    };
    let lane = |rt: &LiveRt, name: &str| names(rt).iter().any(|n| n == name);
    assert!(
        lane(&rt, &format!("{SWIRL}x")),
        "the lane of the agent outside the BMP"
    );
    assert!(lane(&rt, "claude"));
    assert!(
        !names(&rt).iter().any(|n| n.contains("ev")),
        "a header with a hidden character in its actor is dropped"
    );
    // Open both lanes: the note of the first batch and the long one.
    for i in 0..2 {
        let actor = rt.state.app.state().activity.lanes[i].actor.clone();
        update_live(&mut rt, |s| s.ui.set_lane(&actor, true));
    }
    for t in all_text(&rt) {
        assert!(!hidden(&t), "a hidden character reached the tree: {t:?}");
    }
    assert!(
        all_text(&rt)
            .iter()
            .any(|t| t == &format!("Agent note from agent:{SWIRL}x")),
        "the note is attributed to the clean full actor"
    );
    assert!(
        all_text(&rt).iter().any(|t| t.contains("Before")),
        "the label of the checkpoint is Before"
    );
}

#[test]
fn a_node_name_with_hidden_characters_reaches_the_summary_clean_or_not_at_all() {
    // Ops of an agent go through the real app layer: two nodes, one named with U+202E and U+200B inside, one named with nothing but
    // hidden characters. The summary of the row is made where the ops enter (`meldframe-activity`'s `clean_name`, which is
    // `meldframe_text::label`); the panel draws what the row holds.
    let mut rt = live(Theme::Dark);
    let actor = "agent:namer";
    tell(
        &mut rt,
        remote_add(1, actor, "b1:0", "n1", &format!("Hi{RLO}gh{ZWSP}lights")),
    );
    tell(
        &mut rt,
        remote_add(2, actor, "b1:1", "n2", &format!("{ZWSP}{RLO}{ZWSP}")),
    );
    tell(&mut rt, batch_frame(header(1, actor, "b1", None), 1));
    assert_eq!(
        text(&rt, &bk("summary", actor, "b1")).as_deref(),
        Some("2 added: Highlights"),
        "the name is cleaned, and the one that is nothing after that is left out"
    );
    assert!(
        !all_text(&rt).iter().any(|t| hidden(t)),
        "a hidden character reached the tree: {:?}",
        all_text(&rt)
            .iter()
            .filter(|t| hidden(t))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_long_note_is_cut_where_it_enters_and_stays_inside_its_card() {
    let mut rt = hostile();
    let actor = "agent:claude".to_owned();
    update_live(&mut rt, |s| s.ui.set_lane(&actor, true));
    let note = text(&rt, &bk("note-text", "agent:claude", "b3")).expect("the note of batch 3");
    let inner = note.trim_matches(|c| c == '\u{201c}' || c == '\u{201d}');
    assert!(
        inner.chars().count() <= 500,
        "{} characters",
        inner.chars().count()
    );
    assert!(inner.matches('\n').count() <= 3, "at most 3 line breaks");
    assert!(
        inner.starts_with("Hero moved\nline two"),
        "the hidden characters are gone and the rest is as written: {inner:?}"
    );
    let (card, text_rect) = (
        rect(&rt, &bk("batch", "agent:claude", "b3")),
        rect(&rt, &bk("note-text", "agent:claude", "b3")),
    );
    assert!(
        text_rect[0] >= card[0] && text_rect[0] + text_rect[2] <= card[0] + card[2] + 0.5,
        "{text_rect:?} in {card:?}"
    );
    assert!(
        text_rect[1] + text_rect[3] <= card[1] + card[3] + 0.5,
        "the card holds the whole note"
    );
    // A reviewer whose actor holds a hidden character is not shown as the one who last changed it.
    assert!(element(&rt, &bk("review-by", "agent:claude", "b3")).is_none());
}

#[test]
fn the_dot_of_the_lane_wears_the_tone_the_app_layer_gave_the_actor() {
    use meldframe_app_model::{ActorTone, ActorView};
    use meldframe_ui_rune::bound::{Colour, colour};
    let rt = hostile();
    let agent = format!("agent:{SWIRL}x");
    let role = match ActorView::of(&agent).tone {
        ActorTone::Agent1 => Colour::Agent1,
        ActorTone::Agent2 => Colour::Agent2,
        ActorTone::Agent3 => Colour::Agent3,
        ActorTone::Person => Colour::Person,
    };
    assert_eq!(
        element(&rt, &lk("lane-dot", &agent)).unwrap().fill.hex(),
        colour(Theme::Dark, role).hex(),
        "one actor, one colour"
    );
}

#[test]
fn the_count_is_unknown_until_the_app_has_been_told_and_then_the_servers_number() {
    let mut rt = live(Theme::Dark);
    assert!(
        text(&rt, "review-count")
            .unwrap()
            .starts_with("Batches to review: Unknown")
    );
    tell(&mut rt, page(vec![], 0, true));
    assert!(
        element(&rt, "review-count").is_none(),
        "none waiting: nothing said"
    );
    tell(
        &mut rt,
        page(vec![header(1, "agent:x", "b1", None)], 1, false),
    );
    assert_eq!(
        text(&rt, "review-count").as_deref(),
        Some("1 batch to review")
    );
    assert!(
        element(&rt, &bk("review-accepted", "agent:x", "b1")).is_none(),
        "this person may not review"
    );
}

#[test]
fn a_review_button_asks_the_app_layer_which_asks_the_server() {
    let mut rt = live(Theme::Dark);
    tell(
        &mut rt,
        page(vec![header(1, "agent:x", "b1", None)], 1, true),
    );
    press(&mut rt, &bk("review-accepted", "agent:x", "b1"));
    assert!(
        rt.state
            .effects
            .iter()
            .any(|e| e.contains("PutBatchReview")),
        "{:?}",
        rt.state.effects
    );
}

#[test]
fn restore_goes_through_the_question_of_the_app_layer_and_back() {
    let mut rt = live(Theme::Dark);
    let row = |n, seq| CheckpointRow {
        n,
        seq,
        kind: CheckpointKind::Manual,
        label: Some(format!("Point {n}")),
        about: None,
        by: Some(OWN.into()),
        at_ms: 1,
    };
    tell(&mut rt, checkpoints(vec![row(2, 20), row(1, 10)], true));
    // The app layer makes the ids; the checkpoints are keyed by them, newest first.
    let ids: Vec<String> = rt
        .state
        .app
        .state()
        .checkpoints
        .iter()
        .map(|c| c.id.clone())
        .collect();
    assert_eq!(
        text(&rt, &ck("checkpoint-name", &ids[0])).as_deref(),
        Some("Point 2")
    );
    let restore = ck("restore", &ids[1]);
    tab_to(&mut rt, &restore);
    key(&mut rt, Key::Text(" ".into()));
    rest(&mut rt);
    let id = rt.state.app.state().checkpoints[1].id.clone();
    assert_eq!(
        rt.state.app.state().confirm,
        Some(Confirm::Restore { id }),
        "the app layer holds the question"
    );
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert!(
        rt.state.app.state().confirm.is_none(),
        "Escape cancelled it in the app layer"
    );
    assert_eq!(focused(&rt).as_deref(), Some(restore.as_str()));
    // And the confirmed restore asks the transport for the file at the checkpoint.
    press(&mut rt, &restore);
    rest(&mut rt);
    press(&mut rt, "question-yes");
    assert!(
        rt.state
            .effects
            .iter()
            .any(|e| e.contains("FetchCheckpointState")),
        "{:?}",
        rt.state.effects
    );
    assert!(rt.state.app.state().confirm.is_none());
}

#[test]
fn the_hostile_state_is_a_golden_in_both_themes_with_both_lanes_open() {
    for theme in Theme::ALL {
        let mut rt = hostile_in(theme);
        for i in 0..2 {
            let actor = rt.state.app.state().activity.lanes[i].actor.clone();
            update_live(&mut rt, |s| s.ui.set_lane(&actor, true));
        }
        let word = if theme == Theme::Dark {
            "dark"
        } else {
            "light"
        };
        golden(&format!("hostile.{word}"), &rt);
    }
}

#[test]
fn the_words_of_the_hostile_names_scenario_are_none_the_glossary_avoids() {
    let mut rt = hostile();
    for i in 0..2 {
        let actor = rt.state.app.state().activity.lanes[i].actor.clone();
        update_live(&mut rt, |s| s.ui.set_lane(&actor, true));
    }
    // The text, label and description of the tree, made of the panel's words and of the names the scenario gives (hostile names cut
    // clean, "Hostile names.", "never shown"): none of them is an avoided word.
    let words = common::avoided::visible_words(&rt);
    assert!(
        words.len() > 30,
        "the scan found the words: {}",
        words.len()
    );
    assert_none_avoided(words.iter().map(String::as_str));
}
