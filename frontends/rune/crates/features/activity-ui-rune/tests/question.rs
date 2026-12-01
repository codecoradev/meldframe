//! The question before a Revert or a Restore, drawn as the kit's Dialog, with the focus rules the kit holds (`meldframe-ui-rune`
//! `tests/focus.rs`): the focus is on Cancel when it opens, Tab and Shift+Tab stay in the dialog, the page under it takes no press (a press
//! there is a press on the scrim, which asks for the close), Escape closes it and the focus goes back to what opened it.
//!
//! The rig answers `AskRevert`, `AskRestore` and the answers the way `meldframe-app` does (`confirm.rs` there holds the real rules): it
//! sets and clears `confirm`. What these tests hold is the drawing and the keyboard of the question, and what each button sends.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;
use rune::Key;

fn busy() -> Rt {
    window(Theme::Dark, fixtures::busy())
}

fn shift_tab(rt: &mut Rt) {
    rt.key(rune::KeyEvent {
        key: Key::Tab,
        mods: rune::Mods {
            shift: true,
            ..rune::Mods::default()
        },
    });
    settle(rt);
}

/// Open the Revert question of batch 3 with the keyboard, as a person does: Tab to Revert, Space.
fn ask_revert(rt: &mut Rt) {
    tab_to(rt, "revert-0-0");
    key(rt, Key::Text(" ".into()));
    rest(rt);
}

const BATCH_3: &str = "BatchRef { actor: \"agent:claude\", key_prefix: \"b3\" }";

#[test]
fn revert_asks_the_question_with_its_words_and_the_focus_on_cancel() {
    let mut rt = busy();
    assert!(element(&rt, "question").is_none(), "nothing is asked yet");
    ask_revert(&mut rt);
    assert!(rt.state.confirm.is_some());
    assert!(
        all_text(&rt).iter().any(|t| t == "Revert Batch 3?"),
        "the title names the batch"
    );
    assert!(
        question_words(&rt)
            .unwrap()
            .starts_with("What its agent wrote last goes back")
    );
    assert_eq!(
        text_of_button(&rt, "question-yes").as_deref(),
        Some("Revert")
    );
    assert_eq!(
        text_of_button(&rt, "question-cancel").as_deref(),
        Some("Cancel")
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("question-cancel"),
        "the safe button has the focus"
    );
}

/// The words of the question as the kit's Dialog draws them (its description, under the title in the header).
fn question_words(rt: &Rt) -> Option<String> {
    // The header holds the title first and the description after it.
    rt.elements()
        .into_iter()
        .filter(|e| e.path.contains("question-dialog/header/") && e.role == "text")
        .filter_map(|e| e.text)
        .nth(1)
}

/// The word on a button: the text of the element under it.
fn text_of_button(rt: &Rt, key: &str) -> Option<String> {
    let path = element(rt, key)?.path;
    rt.elements()
        .into_iter()
        .find(|e| e.path.starts_with(&format!("{path}/")) && e.text.is_some())
        .and_then(|e| e.text)
}

#[test]
fn the_words_of_the_question_are_on_screen_once_and_are_also_its_description() {
    let mut rt = busy();
    ask_revert(&mut rt);
    let words = question_words(&rt).expect("the kit draws the description under the title");
    assert!(words.starts_with("What its agent wrote last goes back"));
    // The kit's Dialog draws its description as the line under the title; a second copy of it in the body was read out twice and
    // took room (the kit's own scenes put only the buttons in the body).
    let drawn = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "text" && e.text.as_deref() == Some(words.as_str()))
        .count();
    assert_eq!(drawn, 1, "the words are drawn once");
    // And the dialog is described by them for a reader that does not see the screen.
    let tree = rt.accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.description() == Some(words.as_str())),
        "the dialog has the words as its description"
    );
}

#[test]
fn the_dialog_traps_the_focus_and_the_page_under_it_takes_no_press() {
    let mut rt = busy();
    ask_revert(&mut rt);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..5 {
        key(&mut rt, Key::Tab);
        seen.insert(focused(&rt).unwrap_or_default());
    }
    for _ in 0..3 {
        shift_tab(&mut rt);
        seen.insert(focused(&rt).unwrap_or_default());
    }
    assert!(
        seen.iter()
            .all(|k| ["question-yes", "question-cancel", "close"].contains(&k.as_str())),
        "the focus left the dialog: {seen:?}"
    );
    assert_eq!(seen.len(), 3, "and it visits all three controls: {seen:?}");
    // A press on a control of the page is a press on the scrim: it asks for the close and does not press Show.
    let before = rt.state.sent.len();
    press(&mut rt, "show-0-0");
    let sent = &rt.state.sent[before..];
    // `all` of nothing is true: a press that sent nothing must not pass. Exactly the close was asked for, and it was Cancel.
    assert!(
        !sent.is_empty(),
        "the press on the page was ignored, not answered as a press on the scrim"
    );
    assert_eq!(
        sent.last().map(String::as_str),
        Some("Action(Activity { op: Cancel })")
    );
    assert!(sent.iter().all(|s| s.contains("Cancel")), "{sent:?}");
    assert!(!rt.state.sent.iter().any(|s| s.contains("SelectBatch")));
}

#[test]
fn escape_cancels_and_the_focus_goes_back_to_revert() {
    let mut rt = busy();
    ask_revert(&mut rt);
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Action(Activity { op: Cancel })")
    );
    assert!(rt.state.confirm.is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("revert-0-0"),
        "back where it was"
    );
}

/// The keys of the lanes and rows are their places (`revert-{lane}-{batch}`), so a lane that moves while the question is open is a
/// known limit of this panel: the question is the app layer's and stays on the batch it names (by actor and prefix), but the focus
/// that Cancel gives back looks for the control by the place it had, and the control is somewhere else now. The test holds what really
/// happens, so that a change of it (keys by actor and prefix, or a kit that remembers the element) is seen and the limit is dropped
/// from the crate's docs.
#[test]
fn a_question_stays_while_the_lanes_move_but_the_focus_is_not_given_back() {
    let mut rt = busy();
    update(&mut rt, |s| {
        // A row of the second lane that can be reverted too, and both lanes open (a lane is open by default only while it is first).
        s.activity.rows[3].revertable = true;
        s.ui.set_lane("agent:cursor", true);
        s.ui.set_lane("agent:claude", true);
    });
    ask_revert(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    // A new batch of the cursor agent puts its lane above claude's.
    update(&mut rt, |s| s.activity.lanes.swap(0, 1));
    assert!(
        all_text(&rt).iter().any(|t| t == "Revert Batch 3?"),
        "the question still names claude's batch 3: the app layer holds it by actor and prefix"
    );
    assert!(
        element(&rt, "revert-1-0").is_some(),
        "claude's batch 3 is in the second lane now"
    );
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert!(rt.state.confirm.is_none(), "Escape cancelled the question");
    assert_eq!(
        focused(&rt),
        None,
        "the focus is given back to nothing: not to claude's Revert (now `revert-1-0`) and not to the other lane's Revert (`revert-0-0`)"
    );
}

#[test]
fn the_buttons_send_the_answer_for_that_batch_and_cancel_sends_cancel() {
    let mut rt = busy();
    ask_revert(&mut rt);
    press(&mut rt, "question-yes");
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some(format!("Action(Activity {{ op: ConfirmRevert {{ batch: {BATCH_3} }} }})").as_str())
    );
    let mut rt = busy();
    ask_revert(&mut rt);
    press(&mut rt, "question-cancel");
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Action(Activity { op: Cancel })")
    );
    // Space on the focused Cancel is the same press.
    let mut rt = busy();
    ask_revert(&mut rt);
    key(&mut rt, Key::Text(" ".into()));
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Action(Activity { op: Cancel })")
    );
}

#[test]
fn a_batch_that_would_change_nothing_says_so_and_has_only_close() {
    let mut rt = busy();
    // Batch 2 is the row the app says is no longer in effect.
    update(&mut rt, |s| {
        s.confirm = Some(meldframe_app_model::Confirm::Revert {
            actor: "agent:claude".into(),
            key_prefix: "b2".into(),
        })
    });
    rest(&mut rt);
    assert!(
        question_words(&rt)
            .unwrap()
            .starts_with("Nothing left to revert")
    );
    assert!(element(&rt, "question-yes").is_none());
    assert_eq!(
        text_of_button(&rt, "question-cancel").as_deref(),
        Some("Close")
    );
    assert!(
        all_text(&rt).iter().any(|t| t == "Revert Batch 2"),
        "no question mark: nothing is asked"
    );
}

#[test]
fn restore_asks_for_the_checkpoint_and_goes_ahead_only_for_it() {
    let mut rt = busy();
    tab_to(&mut rt, "restore-1");
    key(&mut rt, Key::Text(" ".into()));
    rest(&mut rt);
    assert!(
        all_text(&rt)
            .iter()
            .any(|t| t == "Restore Before reverting claude's batch?")
    );
    assert!(
        question_words(&rt)
            .unwrap()
            .starts_with("Restore the file to this point?")
    );
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    press(&mut rt, "question-yes");
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Action(Activity { op: ConfirmRestore { id: \"cp2\" } })")
    );
    // Cancel gives the focus back to Restore of that checkpoint.
    let mut rt = busy();
    tab_to(&mut rt, "restore-1");
    key(&mut rt, Key::Text(" ".into()));
    rest(&mut rt);
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("restore-1"));
}

#[test]
fn a_question_about_what_the_panel_does_not_hold_draws_nothing() {
    let mut rt = busy();
    update(&mut rt, |s| {
        s.confirm = Some(meldframe_app_model::Confirm::Revert {
            actor: "agent:nobody".into(),
            key_prefix: "x".into(),
        })
    });
    assert!(element(&rt, "question").is_none() && element(&rt, "question-cancel").is_none());
    update(&mut rt, |s| {
        s.confirm = Some(meldframe_app_model::Confirm::Restore { id: "gone".into() })
    });
    assert!(element(&rt, "question-cancel").is_none());
}

#[test]
fn a_press_on_a_button_with_the_pointer_opens_the_same_question() {
    let mut rt = busy();
    press(&mut rt, "revert-0-0");
    rest(&mut rt);
    assert!(rt.state.confirm.is_some());
    assert!(all_text(&rt).iter().any(|t| t == "Revert Batch 3?"));
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
}

#[test]
fn the_buttons_of_the_question_have_a_hit_area_of_24_points_or_more() {
    let mut rt = busy();
    ask_revert(&mut rt);
    for key in ["question-yes", "question-cancel"] {
        let r = rect(&rt, key);
        assert!(r[2] >= 24.0 && r[3] >= 24.0, "{key}: {r:?}");
    }
}
