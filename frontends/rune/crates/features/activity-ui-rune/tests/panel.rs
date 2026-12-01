//! The Activity panel on the data of the app layer, with no window: what a lane and a batch show and send, the counts, and the
//! checkpoints, read from the element tree.

mod common;

use activity_ui_rune::review_count_line;
use common::*;
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

fn busy() -> Rt {
    window(Theme::Dark, fixtures::busy())
}

#[test]
fn a_lane_says_who_it_is_what_it_is_doing_and_how_much_it_did() {
    let rt = busy();
    assert_eq!(
        text(&rt, &lk("lane-name", CLAUDE)).as_deref(),
        Some("claude")
    );
    assert_eq!(
        text(&rt, &lk("lane-summary", CLAUDE)).as_deref(),
        Some("Agent, working, 12 changes, 3 batches")
    );
    assert_eq!(
        text(&rt, &lk("lane-summary", CURSOR)).as_deref(),
        Some("Agent, idle, 3 changes, 1 batch")
    );
    // The window's own lane is You, with its kind beside it so that a bare name cannot pass for another lane's.
    assert_eq!(text(&rt, &lk("lane-name", ADA)).as_deref(), Some("You"));
    assert_eq!(
        text(&rt, &lk("lane-summary", ADA)).as_deref(),
        Some("Person, quiet, 1 change, 1 batch")
    );
}

#[test]
fn only_the_first_lane_is_open_until_the_person_opens_another() {
    let mut rt = busy();
    assert!(element(&rt, &lk("lane-body", CLAUDE)).is_some());
    assert!(
        element(&rt, &lk("lane-body", CURSOR)).is_none()
            && element(&rt, &lk("lane-body", ADA)).is_none()
    );
    press(&mut rt, &lk("lane-head", CURSOR));
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Lane { actor: \"agent:cursor\", open: true }")
    );
    assert!(
        element(&rt, &lk("lane-body", CURSOR)).is_some(),
        "the lane opened"
    );
    // Two lanes may use one key prefix (`b1`): each shows its own batch.
    assert_eq!(
        text(&rt, &bk("heading", CURSOR, "b1")).as_deref(),
        Some("Batch 7")
    );
    assert_eq!(
        text(&rt, &bk("heading", CLAUDE, "b1")).as_deref(),
        Some("Batch 1")
    );
    press(&mut rt, &lk("lane-head", CLAUDE));
    assert!(
        element(&rt, &lk("lane-body", CLAUDE)).is_none(),
        "the first lane folded"
    );
    assert!(
        element(&rt, &lk("lane-head", CLAUDE)).is_some(),
        "its header stays"
    );
}

#[test]
fn a_lane_header_says_what_it_does_and_whether_it_is_open() {
    let mut rt = busy();
    let name = |rt: &Rt| {
        element(rt, &lk("lane-head", CLAUDE))
            .and_then(|e| e.label)
            .unwrap()
    };
    assert_eq!(
        name(&rt),
        "Fold claude, Agent, working, 12 changes, 3 batches"
    );
    press(&mut rt, &lk("lane-head", CLAUDE));
    assert_eq!(
        name(&rt),
        "Open claude, Agent, working, 12 changes, 3 batches"
    );
    let tree = rt.accessibility_tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some(&lk("lane-head", CLAUDE)))
        .unwrap();
    assert_eq!(node.is_expanded(), Some(false));
}

#[test]
fn the_dot_of_a_lane_wears_the_colour_of_its_tone() {
    use meldframe_ui_rune::bound::{Colour, colour};
    let rt = busy();
    for (key, role) in [
        (&lk("lane-dot", CLAUDE), Colour::Agent1),
        (&lk("lane-dot", CURSOR), Colour::Agent2),
        (&lk("lane-dot", ADA), Colour::Person),
    ] {
        assert_eq!(
            element(&rt, key).unwrap().fill.hex(),
            colour(Theme::Dark, role).hex(),
            "{key}"
        );
    }
}

#[test]
fn a_batch_says_its_number_how_far_it_got_when_and_what_it_did() {
    let rt = busy();
    assert_eq!(
        text(&rt, &bk("heading", CLAUDE, "b3")).as_deref(),
        Some("Batch 3")
    );
    assert_eq!(
        text(&rt, &bk("status", CLAUDE, "b3")).as_deref(),
        Some("Applied")
    );
    assert_eq!(
        text(&rt, &bk("status", CLAUDE, "b2")).as_deref(),
        Some("18 of 30 applied")
    );
    assert_eq!(
        text(&rt, &bk("clock", CLAUDE, "b3")).as_deref(),
        Some("22:13:20")
    );
    assert_eq!(
        text(&rt, &bk("summary", CLAUDE, "b3")).as_deref(),
        Some("2 added, 1 changed: Hero, Title")
    );
    assert_eq!(
        text(&rt, &bk("summary", CLAUDE, "b2")).as_deref(),
        Some("5 changed, 1 removed: Card")
    );
    // A batch from a header alone holds no ops, so it has no summary, and one that changed nothing says so.
    assert!(element(&rt, &bk("summary", CLAUDE, "b1")).is_none());
}

#[test]
fn a_batch_the_app_says_is_no_longer_in_effect_says_so() {
    let rt = busy();
    assert!(
        text(&rt, &bk("not-in-effect", CLAUDE, "b2"))
            .unwrap()
            .starts_with("Not in effect any more")
    );
    assert!(element(&rt, &bk("not-in-effect", CLAUDE, "b3")).is_none());
}

#[test]
fn the_note_is_quoted_and_attributed_to_its_full_actor() {
    let rt = busy();
    assert_eq!(
        text(&rt, &bk("note-from", CLAUDE, "b3")).as_deref(),
        Some("Agent note from agent:claude")
    );
    assert_eq!(
        text(&rt, &bk("note-text", CLAUDE, "b3")).as_deref(),
        Some("\u{201c}Moved the hero into the grid.\nThe title follows it.\u{201d}")
    );
    assert!(
        element(&rt, &bk("note", CLAUDE, "b2")).is_none(),
        "a batch with no note has no quotation"
    );
}

#[test]
fn the_review_buttons_show_only_to_a_person_who_may_review_and_only_for_the_other_states() {
    let mut rt = busy();
    // Batch 3 needs review: Accept and Clear. Batch 2 is not reviewed: Accept and Needs review. Batch 1 is accepted.
    let keys = |rt: &Rt, prefix: &str| {
        ["accepted", "needsreview", "unreviewed"]
            .into_iter()
            .filter(|s| element(rt, &bk(&format!("review-{s}"), CLAUDE, prefix)).is_some())
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&rt, "b3"), ["accepted", "unreviewed"]);
    assert_eq!(keys(&rt, "b2"), ["accepted", "needsreview"]);
    assert_eq!(keys(&rt, "b1"), ["needsreview", "unreviewed"]);
    update(&mut rt, |s| s.activity.can_review = false);
    assert!(
        keys(&rt, "b3").is_empty() && keys(&rt, "b2").is_empty(),
        "the server does not let this person review"
    );
}

#[test]
fn a_press_on_a_review_button_show_and_revert_sends_the_action_for_that_batch() {
    let mut rt = busy();
    press(&mut rt, &bk("review-accepted", CLAUDE, "b2"));
    press(&mut rt, &bk("show", CLAUDE, "b2"));
    press(&mut rt, &bk("revert", CLAUDE, "b2"));
    assert_eq!(
        rt.state.sent,
        [
            "Action(SetBatchReview { batch: BatchRef { actor: \"agent:claude\", key_prefix: \"b2\" }, state: Accepted })",
            "Action(SelectBatch { batch: BatchRef { actor: \"agent:claude\", key_prefix: \"b2\" } })",
            "Action(Activity { op: AskRevert { batch: BatchRef { actor: \"agent:claude\", key_prefix: \"b2\" } } })",
        ]
    );
}

#[test]
fn each_review_button_sends_its_own_state_for_its_own_batch() {
    // Accept alone cannot tell the buttons apart (a button that always sent Accepted passed): press the other two as well, on
    // batches that offer them (batch 2 offers Needs review, batch 3 offers Clear).
    let mut rt = busy();
    press(&mut rt, &bk("review-needsreview", CLAUDE, "b2"));
    press(&mut rt, &bk("review-unreviewed", CLAUDE, "b3"));
    press(&mut rt, &bk("review-accepted", CLAUDE, "b3"));
    let (b2, b3) = (
        "BatchRef { actor: \"agent:claude\", key_prefix: \"b2\" }",
        "BatchRef { actor: \"agent:claude\", key_prefix: \"b3\" }",
    );
    assert_eq!(
        rt.state.sent,
        [
            format!("Action(SetBatchReview {{ batch: {b2}, state: NeedsReview }})"),
            format!("Action(SetBatchReview {{ batch: {b3}, state: Unreviewed }})"),
            format!("Action(SetBatchReview {{ batch: {b3}, state: Accepted }})"),
        ]
    );
}

#[test]
fn show_waits_for_nodes_and_a_batch_that_cannot_be_reverted_says_so() {
    let rt = busy();
    // Batch 1 has no nodes to select and cannot be reverted from this page.
    let show = rt.accessibility_tree();
    let (_, node) = show
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some(&bk("show", CLAUDE, "b1")))
        .unwrap();
    assert!(node.is_disabled(), "Show has no nodes to select");
    assert!(element(&rt, &bk("revert", CLAUDE, "b1")).is_none());
    assert_eq!(
        text(&rt, &bk("not-revertable", CLAUDE, "b1")).as_deref(),
        Some("Cannot be reverted from this page.")
    );
    assert!(
        element(&rt, &bk("revert", CLAUDE, "b3")).is_some()
            && element(&rt, &bk("not-revertable", CLAUDE, "b3")).is_none()
    );
}

#[test]
fn a_batch_from_before_the_page_loaded_has_no_number_no_review_and_no_revert_and_no_line_about_it()
{
    let mut rt = busy();
    update(&mut rt, |s| {
        let r = fixtures::row(
            "agent:claude",
            "b3",
            None,
            json!({"status": "headerless", "commands": null, "revertable": false, "summary": null, "canShow": false}),
        );
        s.activity.rows[0] = common::value(r);
    });
    assert_eq!(
        text(&rt, &bk("heading", CLAUDE, "b3")).as_deref(),
        Some("Batch without a number")
    );
    assert_eq!(
        text(&rt, &bk("status", CLAUDE, "b3")).as_deref(),
        Some("No header: no number, note or review")
    );
    assert!(
        element(&rt, &bk("review", CLAUDE, "b3")).is_none(),
        "no review state for a row with no header"
    );
    assert!(
        element(&rt, &bk("review-set", CLAUDE, "b3")).is_none(),
        "and no review buttons"
    );
    assert!(element(&rt, &bk("revert", CLAUDE, "b3")).is_none());
    // The web copy (`BatchItem.svelte`, `{:else if row.n !== null}`, and its test "offers neither the button nor the line about it for a
    // row with no number") says nothing about Revert for such a row: its status line already says it has no header.
    assert!(
        element(&rt, &bk("not-revertable", CLAUDE, "b3")).is_none(),
        "no Cannot be reverted line for a row with no number, as the web copy has it"
    );
}

/// The description the accessibility tree gives the card keyed `key`.
fn described(rt: &Rt, key: &str) -> Option<String> {
    let tree = rt.accessibility_tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some(key))
        .unwrap_or_else(|| panic!("{key} is not in the accessibility tree"));
    node.description().map(str::to_owned)
}

#[test]
fn the_shown_batch_is_marked_in_its_border_and_in_words_and_the_others_are_not() {
    use meldframe_ui_rune::bound::{Colour, colour};
    let rt = busy();
    let border = |key: &str| element(&rt, key).unwrap().border_color.map(|c| c.hex());
    assert_eq!(
        border(&bk("batch", CLAUDE, "b2")),
        Some(colour(Theme::Dark, Colour::Selection).hex())
    );
    assert_eq!(
        border(&bk("batch", CLAUDE, "b3")),
        Some(colour(Theme::Dark, Colour::Hairline).hex())
    );
    // The web copy sets aria-current on it; Rune has none, so the card says it in its description: the colour is not the only mark.
    assert_eq!(
        described(&rt, &bk("batch", CLAUDE, "b2")).as_deref(),
        Some("Shown on the canvas")
    );
    assert_eq!(described(&rt, &bk("batch", CLAUDE, "b3")), None);
    assert_eq!(described(&rt, &bk("batch", CLAUDE, "b1")), None);
}

#[test]
fn two_lanes_that_share_a_key_prefix_do_not_share_the_selection() {
    use meldframe_app_model::BatchRef;
    use meldframe_ui_rune::bound::{Colour, colour};
    // claude/b1 (lane 0, third batch) and cursor/b1 (lane 1, its only batch) have one prefix and are two batches.
    let mut rt = busy();
    update(&mut rt, |s| {
        s.ui.set_lane("agent:cursor", true);
        s.activity.selected = Some(BatchRef {
            actor: "agent:cursor".into(),
            key_prefix: "b1".into(),
        });
    });
    let on = |rt: &Rt| -> Vec<String> {
        [
            bk("batch", CLAUDE, "b3"),
            bk("batch", CLAUDE, "b2"),
            bk("batch", CLAUDE, "b1"),
            bk("batch", CURSOR, "b1"),
        ]
        .into_iter()
        .filter(|k| {
            element(rt, k).unwrap().border_color.map(|c| c.hex())
                == Some(colour(Theme::Dark, Colour::Selection).hex())
        })
        .collect()
    };
    assert_eq!(
        on(&rt),
        [bk("batch", CURSOR, "b1")],
        "only the cursor's batch"
    );
    assert_eq!(described(&rt, &bk("batch", CLAUDE, "b1")), None);
    update(&mut rt, |s| {
        s.activity.selected = Some(BatchRef {
            actor: "agent:claude".into(),
            key_prefix: "b1".into(),
        });
    });
    assert_eq!(on(&rt), [bk("batch", CLAUDE, "b1")], "only claude's batch");
    assert_eq!(
        described(&rt, &bk("batch", CLAUDE, "b1")).as_deref(),
        Some("Shown on the canvas")
    );
    assert_eq!(described(&rt, &bk("batch", CURSOR, "b1")), None);
}

#[test]
fn the_count_to_review_is_on_screen_as_the_number_or_unknown_and_nothing_for_zero() {
    let unknown = review_count_line(None).unwrap();
    let rt = busy();
    assert_eq!(
        text(&rt, "review-count").as_deref(),
        Some("3 batches to review")
    );
    let rt = window(Theme::Dark, fixtures::empty_unknown());
    assert_eq!(text(&rt, "review-count").as_deref(), Some(unknown.as_str()));
    let mut rt = busy();
    update(&mut rt, |s| s.activity.unreviewed_count = Some(0));
    assert!(element(&rt, "review-count").is_none());
}

#[test]
fn an_empty_file_says_nothing_yet() {
    let rt = window(Theme::Dark, fixtures::empty_unknown());
    assert!(
        text(&rt, "activity-empty")
            .unwrap()
            .starts_with("Nothing yet.")
    );
    assert!(element(&busy(), "activity-empty").is_none());
}

#[test]
fn show_older_batches_is_there_only_when_the_app_says_there_are_older_ones_and_asks_for_them() {
    let mut rt = busy();
    press(&mut rt, "older");
    assert_eq!(rt.state.sent, ["Action(LoadOlderBatches)"]);
    update(&mut rt, |s| s.activity.has_older = false);
    assert!(element(&rt, "older").is_none());
}

#[test]
fn the_buttons_keep_their_own_width_and_do_not_stretch_over_the_card() {
    let rt = busy();
    for key in [
        "older",
        &bk("show", CLAUDE, "b3"),
        &bk("revert", CLAUDE, "b3"),
        &bk("review-accepted", CLAUDE, "b3"),
    ] {
        assert!(rect(&rt, key)[2] < 160.0, "{key} is {:?}", rect(&rt, key));
    }
}

#[test]
fn the_review_buttons_say_which_batch_they_are_for() {
    let rt = busy();
    let label = |key: &str| element(&rt, key).and_then(|e| e.label);
    assert_eq!(
        label(&bk("review-accepted", CLAUDE, "b2")).as_deref(),
        Some("Accept: Batch 2")
    );
    assert_eq!(
        label(&bk("review-needsreview", CLAUDE, "b2")).as_deref(),
        Some("Needs review: Batch 2")
    );
    assert_eq!(
        label(&bk("review-unreviewed", CLAUDE, "b3")).as_deref(),
        Some("Clear: Batch 3")
    );
    assert_eq!(
        label(&bk("review-set", CLAUDE, "b2")).as_deref(),
        Some("Review Batch 2")
    );
}

#[test]
fn a_lane_header_answers_space_and_return_as_the_kits_buttons_do() {
    let mut rt = busy();
    tab_to(&mut rt, &lk("lane-head", CLAUDE));
    key(&mut rt, rune::Key::Text(" ".into()));
    assert!(
        element(&rt, &lk("lane-body", CLAUDE)).is_none(),
        "Space folded the lane"
    );
    key(&mut rt, rune::Key::Enter);
    assert!(
        element(&rt, &lk("lane-body", CLAUDE)).is_some(),
        "Return opened it"
    );
}
