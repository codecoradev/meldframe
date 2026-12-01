//! The words of the Activity panel and its view state, on the rows of the app layer: how a lane, a batch, a review state and a
//! checkpoint are called, which review buttons a row has, and what the host remembers of the lanes. Pure: no window.

mod common;

use activity_ui_rune::*;
use common::fixtures::*;
use common::value;
use meldframe_app_model::{CheckpointsStatus, ReviewState};
use serde_json::json;

#[test]
fn lanes_join_their_rows_by_actor_and_prefix_and_say_what_each_is() {
    let d = busy();
    let lanes = lane_views(&d.activity, "person:ada");
    let names: Vec<_> = lanes.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        ["claude", "cursor", "You"],
        "the window's own lane is You"
    );
    assert_eq!(
        lane_summary(&lanes[0]),
        "Agent, working, 12 changes, 3 batches"
    );
    assert_eq!(lane_summary(&lanes[1]), "Agent, idle, 3 changes, 1 batch");
    assert_eq!(lane_summary(&lanes[2]), "Person, quiet, 1 change, 1 batch");
    // Two lanes use the prefix `b1`: each gets its own row.
    let numbers = |i: usize| lanes[i].rows.iter().map(|r| r.n).collect::<Vec<_>>();
    assert_eq!(numbers(0), [Some(3), Some(2), Some(1)]);
    assert_eq!(numbers(1), [Some(7)]);
}

#[test]
fn a_prefix_the_rows_do_not_hold_is_left_out_of_its_lane() {
    let mut d = busy();
    d.activity.lanes[0].batches.push("gone".into());
    assert_eq!(lane_views(&d.activity, "person:ada")[0].rows.len(), 3);
}

#[test]
fn a_batch_is_headed_and_its_progress_and_summary_are_worded() {
    let d = busy();
    let rows = &d.activity.rows;
    assert_eq!(batch_heading(&rows[0]), "Batch 3");
    assert_eq!(status_words(&rows[0]), "Applied");
    assert_eq!(status_words(&rows[1]), "18 of 30 applied");
    assert_eq!(
        summary_words(rows[0].summary.as_ref()).as_deref(),
        Some("2 added, 1 changed: Hero, Title")
    );
    assert_eq!(
        summary_words(rows[1].summary.as_ref()).as_deref(),
        Some("5 changed, 1 removed: Card")
    );
    assert_eq!(
        summary_words(rows[3].summary.as_ref()).as_deref(),
        Some("No node changed")
    );
    assert_eq!(
        summary_words(rows[2].summary.as_ref()),
        None,
        "a header alone holds no ops"
    );
    let old: meldframe_app_model::BatchRow = value(row(
        "agent:x",
        "p",
        None,
        json!({"status": "headerless", "commands": null}),
    ));
    assert_eq!(batch_heading(&old), "Batch without a number");
    assert_eq!(status_words(&old), "No header: no number, note or review");
    let arriving: meldframe_app_model::BatchRow =
        value(row("agent:x", "p", Some(1), json!({"status": "building"})));
    assert_eq!(status_words(&arriving), "Arriving");
    let partial: meldframe_app_model::BatchRow = value(row(
        "agent:x",
        "p",
        Some(1),
        json!({"status": "partial", "commands": null, "written": 5}),
    ));
    assert_eq!(
        status_words(&partial),
        "5 applied",
        "a row of ops alone does not know how many there were"
    );
}

#[test]
fn the_clock_is_written_in_the_zone_it_is_given() {
    assert_eq!(clock_text(T, 0), "22:13:20");
    assert_eq!(
        clock_text(T, 120),
        "00:13:20",
        "two hours east of UTC: after midnight"
    );
    assert_eq!(clock_text(T, -300), "17:13:20", "five hours west");
    assert_eq!(clock_text(0, 0), "00:00:00");
}

#[test]
fn the_review_state_is_in_words_with_who_last_changed_it_and_never_unreviewed_by() {
    let d = busy();
    assert_eq!(review_words(ReviewState::Unreviewed), "Not reviewed");
    assert_eq!(review_words(ReviewState::Accepted), "Accepted");
    assert_eq!(review_words(ReviewState::NeedsReview), "Needs review");
    assert_eq!(
        reviewed_by(&d.activity.rows[0], 0).as_deref(),
        Some("Last changed by person:ada at 22:12:50")
    );
    assert_eq!(reviewed_by(&d.activity.rows[1], 0), None);
    let no_time: meldframe_app_model::BatchRow = value(row(
        "agent:x",
        "p",
        Some(1),
        json!({"reviewedBy": "person:bo", "reviewedAtMs": null}),
    ));
    assert_eq!(
        reviewed_by(&no_time, 0).as_deref(),
        Some("Last changed by person:bo")
    );
}

#[test]
fn a_row_has_the_review_buttons_for_the_other_states_only_when_this_person_may_review_and_it_has_a_number()
 {
    let d = busy();
    let states = |i: usize, can: bool| {
        review_choices(&d.activity.rows[i], can)
            .into_iter()
            .map(|(s, _)| s)
            .collect::<Vec<_>>()
    };
    use ReviewState::*;
    assert_eq!(states(0, true), [Accepted, Unreviewed], "it needs review");
    assert_eq!(
        states(1, true),
        [Accepted, NeedsReview],
        "it is not reviewed"
    );
    assert_eq!(states(2, true), [NeedsReview, Unreviewed], "it is accepted");
    assert!(
        states(0, false).is_empty(),
        "the server does not let this person review"
    );
    let old: meldframe_app_model::BatchRow =
        value(row("agent:x", "p", None, json!({"status": "headerless"})));
    assert!(
        review_choices(&old, true).is_empty(),
        "a row with no number cannot be reviewed"
    );
    assert_eq!(
        review_choices(&d.activity.rows[1], true)
            .iter()
            .map(|(_, l)| *l)
            .collect::<Vec<_>>(),
        ["Accept", "Needs review"]
    );
}

#[test]
fn a_checkpoint_is_named_and_attributed_by_its_kind() {
    let d = busy();
    let cps = &d.checkpoints;
    assert_eq!(checkpoint_words(&cps[0]), "Before the review");
    assert_eq!(checkpoint_by(&cps[0]).as_deref(), Some("Made by ada"));
    assert_eq!(checkpoint_words(&cps[1]), "Before reverting claude's batch");
    assert_eq!(
        checkpoint_by(&cps[1]),
        None,
        "only a manual one says who made it"
    );
    assert_eq!(checkpoint_words(&cps[2]), "Before claude's run");
    let bare: meldframe_app_model::Checkpoint = value(checkpoint("c", 1, 1, "manual", json!({})));
    assert_eq!(
        checkpoint_words(&bare),
        "Checkpoint",
        "a manual one with no label"
    );
    let empty: meldframe_app_model::Checkpoint =
        value(checkpoint("c", 1, 1, "manual", json!({"label": ""})));
    assert_eq!(
        checkpoint_words(&empty),
        "Checkpoint",
        "and one whose label came to nothing"
    );
    let restore: meldframe_app_model::Checkpoint =
        value(checkpoint("c", 1, 1, "beforeRestore", json!({})));
    assert_eq!(checkpoint_words(&restore), "Before a restore");
    let anon: meldframe_app_model::Checkpoint = value(checkpoint("c", 1, 1, "runStart", json!({})));
    assert_eq!(checkpoint_words(&anon), "Before an actor's run");
}

#[test]
fn why_create_cannot_be_used_is_what_the_app_knows_and_blames_nobody() {
    assert_eq!(create_why_not(true, CheckpointsStatus::Loaded), None);
    assert_eq!(
        create_why_not(false, CheckpointsStatus::Unread),
        Some("The checkpoints have not loaded yet.")
    );
    assert_eq!(
        create_why_not(false, CheckpointsStatus::Absent),
        Some("This server does not keep checkpoints.")
    );
    assert_eq!(
        create_why_not(false, CheckpointsStatus::Loaded),
        Some("You may not make checkpoints in this file.")
    );
}

#[test]
fn the_count_to_review_is_a_number_a_word_for_one_nothing_for_none_and_unknown_when_not_known() {
    assert_eq!(
        review_count_line(Some(3)).as_deref(),
        Some("3 batches to review")
    );
    assert_eq!(
        review_count_line(Some(1)).as_deref(),
        Some("1 batch to review")
    );
    assert_eq!(review_count_line(Some(0)), None);
    assert_eq!(
        review_count_line(None).as_deref(),
        Some("Batches to review: Unknown. The list of batches has not loaded."),
        "unknown is said in words and is never a zero or nothing"
    );
    assert_eq!(plural(2, "batch", "batches"), "2 batches");
}

#[test]
fn only_the_first_lane_is_open_until_the_person_opens_or_folds_one() {
    let mut ui = PanelUi::default();
    assert!(ui.lane_open("agent:a", 0) && !ui.lane_open("agent:b", 1));
    ui.set_lane("agent:b", true);
    ui.set_lane("agent:a", false);
    assert!(ui.lane_open("agent:b", 1) && !ui.lane_open("agent:a", 0));
    assert!(
        !ui.lane_open("agent:c", 2),
        "a lane with no choice follows the default"
    );
}

#[test]
fn asking_to_revert_opens_the_lane_of_the_batch_and_no_other_action_or_lane_is_pinned() {
    use meldframe_app_model::{Action, ActivityOp, BatchRef};
    let batch = BatchRef {
        actor: "agent:b".into(),
        key_prefix: "p".into(),
    };
    let mut ui = PanelUi::default();
    assert!(!ui.lane_open("agent:b", 1));
    ui.sent(&Action::SelectBatch {
        batch: batch.clone(),
    });
    assert!(!ui.lane_open("agent:b", 1), "Show pins nothing");
    ui.sent(&Action::Activity {
        op: ActivityOp::AskRevert { batch },
    });
    assert!(ui.lane_open("agent:b", 1), "its lane is open at any place");
    assert!(ui.lane_open("agent:b", 5));
    assert!(!ui.lane_open("agent:c", 1), "another lane is not pinned");
}
