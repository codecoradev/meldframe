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
    assert_eq!(text(&rt, "lane-name-0").as_deref(), Some("claude"));
    assert_eq!(
        text(&rt, "lane-summary-0").as_deref(),
        Some("Agent, working, 12 changes, 3 batches")
    );
    assert_eq!(
        text(&rt, "lane-summary-1").as_deref(),
        Some("Agent, idle, 3 changes, 1 batch")
    );
    // The window's own lane is You, with its kind beside it so that a bare name cannot pass for another lane's.
    assert_eq!(text(&rt, "lane-name-2").as_deref(), Some("You"));
    assert_eq!(
        text(&rt, "lane-summary-2").as_deref(),
        Some("Person, quiet, 1 change, 1 batch")
    );
}

#[test]
fn only_the_first_lane_is_open_until_the_person_opens_another() {
    let mut rt = busy();
    assert!(element(&rt, "lane-body-0").is_some());
    assert!(element(&rt, "lane-body-1").is_none() && element(&rt, "lane-body-2").is_none());
    press(&mut rt, "lane-head-1");
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Lane { actor: \"agent:cursor\", open: true }")
    );
    assert!(element(&rt, "lane-body-1").is_some(), "the lane opened");
    // Two lanes may use one key prefix (`b1`): each shows its own batch.
    assert_eq!(text(&rt, "heading-1-0").as_deref(), Some("Batch 7"));
    assert_eq!(text(&rt, "heading-0-2").as_deref(), Some("Batch 1"));
    press(&mut rt, "lane-head-0");
    assert!(
        element(&rt, "lane-body-0").is_none(),
        "the first lane folded"
    );
    assert!(element(&rt, "lane-head-0").is_some(), "its header stays");
}

#[test]
fn a_lane_header_says_what_it_does_and_whether_it_is_open() {
    let mut rt = busy();
    let name = |rt: &Rt| element(rt, "lane-head-0").and_then(|e| e.label).unwrap();
    assert_eq!(
        name(&rt),
        "Fold claude, Agent, working, 12 changes, 3 batches"
    );
    press(&mut rt, "lane-head-0");
    assert_eq!(
        name(&rt),
        "Open claude, Agent, working, 12 changes, 3 batches"
    );
    let tree = rt.accessibility_tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some("lane-head-0"))
        .unwrap();
    assert_eq!(node.is_expanded(), Some(false));
}

#[test]
fn the_dot_of_a_lane_wears_the_colour_of_its_tone() {
    use meldframe_ui_rune::bound::{Colour, colour};
    let rt = busy();
    for (key, role) in [
        ("lane-dot-0", Colour::Agent1),
        ("lane-dot-1", Colour::Agent2),
        ("lane-dot-2", Colour::Person),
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
    assert_eq!(text(&rt, "heading-0-0").as_deref(), Some("Batch 3"));
    assert_eq!(text(&rt, "status-0-0").as_deref(), Some("Applied"));
    assert_eq!(text(&rt, "status-0-1").as_deref(), Some("18 of 30 applied"));
    assert_eq!(text(&rt, "clock-0-0").as_deref(), Some("22:13:20"));
    assert_eq!(
        text(&rt, "summary-0-0").as_deref(),
        Some("2 added, 1 changed: Hero, Title")
    );
    assert_eq!(
        text(&rt, "summary-0-1").as_deref(),
        Some("5 changed, 1 removed: Card")
    );
    // A batch from a header alone holds no ops, so it has no summary, and one that changed nothing says so.
    assert!(element(&rt, "summary-0-2").is_none());
}

#[test]
fn a_batch_the_app_says_is_no_longer_in_effect_says_so() {
    let rt = busy();
    assert!(
        text(&rt, "not-in-effect-0-1")
            .unwrap()
            .starts_with("Not in effect any more")
    );
    assert!(element(&rt, "not-in-effect-0-0").is_none());
}

#[test]
fn the_note_is_quoted_and_attributed_to_its_full_actor() {
    let rt = busy();
    assert_eq!(
        text(&rt, "note-from-0-0").as_deref(),
        Some("Agent note from agent:claude")
    );
    assert_eq!(
        text(&rt, "note-text-0-0").as_deref(),
        Some("\u{201c}Moved the hero into the grid.\nThe title follows it.\u{201d}")
    );
    assert!(
        element(&rt, "note-0-1").is_none(),
        "a batch with no note has no quotation"
    );
}

#[test]
fn the_review_buttons_show_only_to_a_person_who_may_review_and_only_for_the_other_states() {
    let mut rt = busy();
    // Batch 3 needs review: Accept and Clear. Batch 2 is not reviewed: Accept and Needs review. Batch 1 is accepted.
    let keys = |rt: &Rt, li: usize, bi: usize| {
        ["accepted", "needsreview", "unreviewed"]
            .into_iter()
            .filter(|s| element(rt, &format!("review-{s}-{li}-{bi}")).is_some())
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&rt, 0, 0), ["accepted", "unreviewed"]);
    assert_eq!(keys(&rt, 0, 1), ["accepted", "needsreview"]);
    assert_eq!(keys(&rt, 0, 2), ["needsreview", "unreviewed"]);
    update(&mut rt, |s| s.activity.can_review = false);
    assert!(
        keys(&rt, 0, 0).is_empty() && keys(&rt, 0, 1).is_empty(),
        "the server does not let this person review"
    );
}

#[test]
fn a_press_on_a_review_button_show_and_revert_sends_the_action_for_that_batch() {
    let mut rt = busy();
    press(&mut rt, "review-accepted-0-1");
    press(&mut rt, "show-0-1");
    press(&mut rt, "revert-0-1");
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
fn show_waits_for_nodes_and_a_batch_that_cannot_be_reverted_says_so() {
    let rt = busy();
    // Batch 1 has no nodes to select and cannot be reverted from this page.
    let show = rt.accessibility_tree();
    let (_, node) = show
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some("show-0-2"))
        .unwrap();
    assert!(node.is_disabled(), "Show has no nodes to select");
    assert!(element(&rt, "revert-0-2").is_none());
    assert_eq!(
        text(&rt, "not-revertable-0-2").as_deref(),
        Some("Cannot be reverted from this page.")
    );
    assert!(element(&rt, "revert-0-0").is_some() && element(&rt, "not-revertable-0-0").is_none());
}

#[test]
fn a_batch_from_before_the_page_loaded_has_no_number_no_review_and_says_it_cannot_be_reverted() {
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
        text(&rt, "heading-0-0").as_deref(),
        Some("Batch without a number")
    );
    assert_eq!(
        text(&rt, "status-0-0").as_deref(),
        Some("No header: no number, note or review")
    );
    assert!(
        element(&rt, "review-0-0").is_none(),
        "no review state for a row with no header"
    );
    assert!(
        element(&rt, "review-set-0-0").is_none(),
        "and no review buttons"
    );
    assert!(element(&rt, "revert-0-0").is_none());
}

#[test]
fn the_selected_batch_is_marked_in_its_border_and_the_others_are_not() {
    use meldframe_ui_rune::bound::{Colour, colour};
    let rt = busy();
    let border = |key: &str| element(&rt, key).unwrap().border_color.map(|c| c.hex());
    assert_eq!(
        border("batch-0-1"),
        Some(colour(Theme::Dark, Colour::Selection).hex())
    );
    assert_eq!(
        border("batch-0-0"),
        Some(colour(Theme::Dark, Colour::Hairline).hex())
    );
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
    for key in ["older", "show-0-0", "revert-0-0", "review-accepted-0-0"] {
        assert!(rect(&rt, key)[2] < 160.0, "{key} is {:?}", rect(&rt, key));
    }
}

#[test]
fn the_review_buttons_say_which_batch_they_are_for() {
    let rt = busy();
    let label = |key: &str| element(&rt, key).and_then(|e| e.label);
    assert_eq!(
        label("review-accepted-0-1").as_deref(),
        Some("Accept: Batch 2")
    );
    assert_eq!(
        label("review-needsreview-0-1").as_deref(),
        Some("Needs review: Batch 2")
    );
    assert_eq!(
        label("review-unreviewed-0-0").as_deref(),
        Some("Clear: Batch 3")
    );
    assert_eq!(label("review-set-0-1").as_deref(), Some("Review Batch 2"));
}

#[test]
fn a_lane_header_answers_space_and_return_as_the_kits_buttons_do() {
    let mut rt = busy();
    tab_to(&mut rt, "lane-head-0");
    key(&mut rt, rune::Key::Text(" ".into()));
    assert!(
        element(&rt, "lane-body-0").is_none(),
        "Space folded the lane"
    );
    key(&mut rt, rune::Key::Enter);
    assert!(element(&rt, "lane-body-0").is_some(), "Return opened it");
}
