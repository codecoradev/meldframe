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
    let revert = in_card(rt, "Batch 3", "revert").expect("Revert of batch 3");
    tab_to(rt, &revert);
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
    press(&mut rt, &bk("show", CLAUDE, "b3"));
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
        Some(bk("revert", CLAUDE, "b3").as_str()),
        "back where it was"
    );
}

/// The control that starts with `kind` inside the card whose name is `card` (a batch's heading, a checkpoint's words). It finds the
/// card by its name and the control by where it stands in the card, not by key, so that it says which batch or checkpoint a focus is on
/// whatever the keys are.
fn in_card(rt: &Rt, card: &str, kind: &str) -> Option<String> {
    let path = rt
        .elements()
        .into_iter()
        .find(|e| e.role == "group" && e.label.as_deref() == Some(card))?
        .path;
    rt.elements()
        .into_iter()
        .find(|e| {
            e.path.starts_with(&format!("{path}/"))
                && e.key.as_deref().is_some_and(|k| k.starts_with(kind))
        })
        .and_then(|e| e.key)
}

/// The control that has the focus, with the path it stands at.
fn focus_path(rt: &Rt) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .map(|e| e.path)
}

/// The path of the control that starts with `kind` inside the card named `card`.
fn path_in_card(rt: &Rt, card: &str, kind: &str) -> Option<String> {
    let key = in_card(rt, card, kind)?;
    let card_path = rt
        .elements()
        .into_iter()
        .find(|e| e.role == "group" && e.label.as_deref() == Some(card))?
        .path;
    rt.elements()
        .into_iter()
        .find(|e| {
            e.key.as_deref() == Some(key.as_str()) && e.path.starts_with(&format!("{card_path}/"))
        })
        .map(|e| e.path)
}

/// The two ways a lane moves under an open question: a new batch of the same agent at the head of its lane (what a working agent does),
/// and another lane that comes above it.
fn a_new_batch_of_claude(s: &mut Shown) {
    let r = fixtures::row(CLAUDE, "b4", Some(4), serde_json::json!({}));
    s.activity.rows.insert(0, value(r));
    s.activity.lanes[0].batches.insert(0, "b4".into());
}

#[test]
fn a_new_batch_in_the_lane_while_the_question_is_open_gives_the_focus_back_to_the_same_batch() {
    let mut rt = busy();
    ask_revert(&mut rt);
    update(&mut rt, a_new_batch_of_claude);
    assert!(
        all_text(&rt).iter().any(|t| t == "Revert Batch 3?"),
        "the question still names batch 3"
    );
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert!(rt.state.confirm.is_none());
    let (b3, b4) = (
        path_in_card(&rt, "Batch 3", "revert").expect("Revert of batch 3"),
        path_in_card(&rt, "Batch 4", "revert").expect("Revert of the new batch 4"),
    );
    assert_ne!(b3, b4);
    assert_eq!(
        focus_path(&rt),
        Some(b3),
        "back on the Revert of batch 3, not of the new batch at its old place"
    );
    // Space there opens the question for batch 3 again, not for batch 4.
    key(&mut rt, Key::Text(" ".into()));
    rest(&mut rt);
    assert!(
        all_text(&rt).iter().any(|t| t == "Revert Batch 3?"),
        "Space on the focused control asks about batch 3"
    );
    assert!(!all_text(&rt).iter().any(|t| t == "Revert Batch 4?"));
}

#[test]
fn a_lane_that_swaps_places_while_the_question_is_open_gives_the_focus_back_to_the_same_batch() {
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
        "the question still names claude's batch 3"
    );
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert!(rt.state.confirm.is_none(), "Escape cancelled the question");
    let (claude, cursor) = (
        path_in_card(&rt, "Batch 3", "revert").expect("claude's Revert"),
        path_in_card(&rt, "Batch 7", "revert").expect("the other lane's Revert"),
    );
    assert_ne!(claude, cursor);
    assert_eq!(
        focus_path(&rt),
        Some(claude),
        "back on claude's Revert, which is in the second lane now"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some(bk("revert", CLAUDE, "b3").as_str())
    );
}

#[test]
fn a_lane_swap_keeps_the_focus_return_when_the_person_never_opened_or_folded_a_lane() {
    // The common case: no `set_lane`. Claude's lane is first, so open by default; the person asks to revert batch 3; another agent's lane
    // comes above it, which would fold it by place and take the Revert out of the tree.
    let mut rt = busy();
    ask_revert(&mut rt);
    update(&mut rt, |s| s.activity.lanes.swap(0, 1));
    assert!(all_text(&rt).iter().any(|t| t == "Revert Batch 3?"));
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert!(rt.state.confirm.is_none(), "Escape cancelled the question");
    let claude = path_in_card(&rt, "Batch 3", "revert").expect("claude's lane stayed open");
    assert_eq!(focus_path(&rt), Some(claude), "back on claude's Revert");
    assert_eq!(
        focused(&rt).as_deref(),
        Some(bk("revert", CLAUDE, "b3").as_str())
    );
}

#[test]
fn a_lane_the_person_never_opened_still_folds_when_it_stops_being_first_and_no_question_is_open() {
    // The known limit, pinned as it is: the default of an untouched lane is by place; only an open question pins its lane.
    let mut rt = busy();
    assert!(
        path_in_card(&rt, "Batch 3", "revert").is_some(),
        "first, so open"
    );
    update(&mut rt, |s| s.activity.lanes.swap(0, 1));
    assert!(
        path_in_card(&rt, "Batch 3", "revert").is_none(),
        "second and never opened: folded"
    );
}

#[test]
fn a_new_checkpoint_while_the_question_is_open_gives_the_focus_back_to_the_same_restore() {
    let mut rt = busy();
    let restore = in_card(&rt, "Before reverting claude's batch", "restore").expect("its Restore");
    tab_to(&mut rt, &restore);
    key(&mut rt, Key::Text(" ".into()));
    rest(&mut rt);
    update(&mut rt, |s| {
        s.checkpoints.insert(
            0,
            value(fixtures::checkpoint(
                "cp4",
                4,
                50,
                "manual",
                serde_json::json!({"label": "Newest"}),
            )),
        );
    });
    assert!(
        all_text(&rt)
            .iter()
            .any(|t| t == "Restore Before reverting claude's batch?"),
        "the question still names checkpoint 2"
    );
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert_eq!(
        focus_path(&rt),
        path_in_card(&rt, "Before reverting claude's batch", "restore"),
        "back on the Restore of the same checkpoint, which is the second row now"
    );
    assert_eq!(focused(&rt).as_deref(), Some(ck("restore", "cp2").as_str()));
}

#[test]
fn a_lane_that_moves_keeps_the_focus_on_its_own_header() {
    let mut rt = busy();
    let head = rt
        .elements()
        .into_iter()
        .find(|e| e.focusable && e.label.as_deref().is_some_and(|l| l.contains("cursor")))
        .and_then(|e| e.key)
        .expect("the header of cursor's lane");
    tab_to(&mut rt, &head);
    update(&mut rt, |s| s.activity.lanes.swap(0, 1));
    let on = rt
        .elements()
        .into_iter()
        .find(|e| e.focused)
        .expect("a focus");
    assert!(
        on.label.as_deref().is_some_and(|l| l.contains("cursor")),
        "the focus stays on the header of cursor's lane: {:?}",
        on.label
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
    tab_to(&mut rt, &ck("restore", "cp2"));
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
    tab_to(&mut rt, &ck("restore", "cp2"));
    key(&mut rt, Key::Text(" ".into()));
    rest(&mut rt);
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some(ck("restore", "cp2").as_str()));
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
    press(&mut rt, &bk("revert", CLAUDE, "b3"));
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
