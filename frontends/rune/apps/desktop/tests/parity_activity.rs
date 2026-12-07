//! The Activity panel through the editor root's window (E8.3.12, the Rune counterpart of `packages/web-panels/scripts/activity-e2e.mjs`):
//! batches of an agent that arrive over the live socket, their lane, numbers, notes as literal text and summaries, the touch rings (in
//! the app layer's state: the canvas draws none), Show, Accept, Needs review and Clear with the count on the tab, the agent's own page
//! with no review controls, a batch with no header and a reload. Revert and Restore are `parity_revert.rs`. The server is the scripted one of `common/server.rs`: it answers the effects the app layer asks of a transport, so what
//! is asserted is what the app layer and the panel do with each answer. The panel's own rules are `activity-ui-rune`'s tests. Headless
//! on Linux, the real app layer; no real server, no MCP, no macOS window and no screen reader.

use activity_ui_rune::keys::{batch as bk, checkpoint as ck, lane as lk};
use canvas_ui_rune::paint;
use meldframe_app::Action;
use rune::Key;
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::activity::*;
use common::design::*;

#[test]
fn batches_of_an_agent_are_numbered_newest_first_with_their_notes_as_text_and_a_summary() {
    let (mut rt, mut server) = started();
    two_batches(&mut rt, &mut server);
    assert_eq!(
        words(&rt, &lk("lane-summary", AGENT)).as_deref(),
        Some("Agent, working, 5 changes, 2 batches")
    );
    // Newest first: batch 2 is above batch 1 in the lane.
    let (b, a) = (
        must(&rt, &bk("batch", AGENT, "b")),
        must(&rt, &bk("batch", AGENT, "a")),
    );
    assert!(b.rect[1] < a.rect[1], "batch 2 is above batch 1");
    assert_eq!(
        words(&rt, &bk("heading", AGENT, "b")).as_deref(),
        Some("Batch 2")
    );
    assert_eq!(
        words(&rt, &bk("status", AGENT, "a")).as_deref(),
        Some("Applied")
    );
    assert_eq!(
        words(&rt, &bk("summary", AGENT, "b"))
            .unwrap()
            .split(':')
            .next(),
        Some("2 changed")
    );
    // The note is the text as it was written, line break and markup included, in quotation marks, from its actor.
    let note = words(&rt, &bk("note-text", AGENT, "b")).unwrap();
    assert_eq!(
        note.trim_matches(|c| c == '\u{201c}' || c == '\u{201d}'),
        NOTE_B
    );
    assert_eq!(
        words(&rt, &bk("note-from", AGENT, "b")).as_deref(),
        Some("Agent note from agent:scribe")
    );
    assert_eq!(
        words(&rt, &bk("note-text", AGENT, "a")).as_deref(),
        Some("\u{201c}Builds the hero.\u{201d}")
    );
    // Both batches are to review, on the tab and in the panel.
    assert_eq!(
        tab_label(&rt).as_deref(),
        Some("Activity 2 batches to review")
    );
    assert_eq!(
        words(&rt, "review-count").as_deref(),
        Some("2 batches to review")
    );
}

#[test]
fn the_touch_rings_are_the_app_layers_and_go_out_when_the_lane_is_quiet_and_the_canvas_draws_none()
{
    let (mut rt, mut server) = started();
    let ops_before = paint(&rt.state.app().scene()).ops.len();
    two_batches(&mut rt, &mut server);
    let state = rt.state.app().state();
    let ring = state
        .activity
        .touches
        .iter()
        .find(|t| t.actor == AGENT)
        .expect("the app layer holds a ring for the agent's working lane");
    assert!(ring.persistent, "a ring stays while the lane works");
    assert!(ring.ids.contains(&"hero".to_owned()), "it covers the hero");
    // Known gap, pinned: the painter has no ring. The two new boxes the batches made are drawn and nothing for the ring: the same file
    // painted with the rings taken away has the same number of operations.
    let with_rings = paint(&rt.state.app().scene()).ops.len();
    assert!(with_rings > ops_before, "the new nodes are drawn");
    // Eleven seconds on, the lane is quiet and the ring is gone; at a minute and a bit it is idle.
    let t = 1_700_000_000_000u64;
    act(&mut rt, vec![Action::Tick { now_ms: t + 11_000 }]);
    assert!(rt.state.app().state().activity.touches.is_empty());
    assert_eq!(
        words(&rt, &lk("lane-summary", AGENT)).as_deref(),
        Some("Agent, quiet, 5 changes, 2 batches")
    );
    act(&mut rt, vec![Action::Tick { now_ms: t + 61_000 }]);
    assert_eq!(
        words(&rt, &lk("lane-summary", AGENT)).as_deref(),
        Some("Agent, idle, 5 changes, 2 batches")
    );
    assert_eq!(
        paint(&rt.state.app().scene()).ops.len(),
        with_rings,
        "the canvas draws the same with and without a ring: it draws none"
    );
}

#[test]
fn show_selects_the_nodes_of_a_batch_and_marks_its_row() {
    let (mut rt, mut server) = started();
    two_batches(&mut rt, &mut server);
    click(&mut rt, &bk("show", AGENT, "b"));
    let mut selected = rt.state.app().state().selection.clone();
    selected.sort();
    assert_eq!(selected, ["heading", "hero"], "the nodes batch 2 touched");
    assert!(
        rt.state.app().state().activity.selected.is_some(),
        "the row is the shown one"
    );
}

#[test]
fn escape_and_cancel_give_the_focus_back_to_revert_and_escape_to_restore_after_a_checkpoint_row_exists()
 {
    let (mut rt, mut server) = started();
    two_batches(&mut rt, &mut server);
    server.add_row("manual", Some("Before the hero"), None, 0);
    act(&mut rt, vec![server.checkpoints_action(true)]);
    let revert = bk("revert", AGENT, "b");
    click(&mut rt, &revert);
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    press(&mut rt, Key::Escape);
    assert_eq!(focused(&rt).as_deref(), Some(revert.as_str()));
    click(&mut rt, &revert);
    click(&mut rt, "question-cancel");
    assert!(rt.state.app().state().confirm.is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some(revert.as_str()),
        "Cancel gives it back too"
    );
    let id = rt.state.app().state().checkpoints[0].id.clone();
    let restore = ck("restore", &id);
    click(&mut rt, &restore);
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    press(&mut rt, Key::Escape);
    assert_eq!(focused(&rt).as_deref(), Some(restore.as_str()));
}

#[test]
fn accept_flag_and_clear_follow_the_server_and_the_tab_count_is_the_servers_number() {
    let (mut rt, mut server) = started();
    two_batches(&mut rt, &mut server);
    server.batch(
        &mut rt,
        3,
        AGENT,
        "c",
        None,
        vec![update(
            "blurb",
            json!({"text": "Written by the third batch"}),
        )],
    );
    assert_eq!(
        tab_label(&rt).as_deref(),
        Some("Activity 3 batches to review")
    );
    let button = |state: &str, prefix: &str| bk(&format!("review-{state}"), AGENT, prefix);
    let review = |rt: &Rt, prefix: &str| inner(rt, &bk("review", AGENT, prefix));
    // Accept 1: nothing changes until the server answers, then the row, the count and who changed it follow.
    click(&mut rt, &button("accepted", "a"));
    server.serve(&mut rt);
    assert!(review(&rt, "a").unwrap().starts_with("Accepted"));
    assert_eq!(
        tab_label(&rt).as_deref(),
        Some("Activity 2 batches to review")
    );
    assert!(
        words(&rt, &bk("review-by", AGENT, "a"))
            .unwrap()
            .starts_with("Last changed by user:desktop"),
        "the row says who changed it"
    );
    assert!(
        element(&rt, &button("accepted", "a")).is_none(),
        "the state a row has is not offered"
    );
    // Flag 2: a flagged batch still counts.
    click(&mut rt, &button("needsreview", "b"));
    server.serve(&mut rt);
    assert!(review(&rt, "b").unwrap().starts_with("Needs review"));
    assert_eq!(
        tab_label(&rt).as_deref(),
        Some("Activity 2 batches to review")
    );
    // Accept 3 and clear it again.
    click(&mut rt, &button("accepted", "c"));
    server.serve(&mut rt);
    assert_eq!(
        tab_label(&rt).as_deref(),
        Some("Activity 1 batch to review")
    );
    click(&mut rt, &button("unreviewed", "c"));
    server.serve(&mut rt);
    assert_eq!(
        tab_label(&rt).as_deref(),
        Some("Activity 2 batches to review")
    );
    assert_eq!(
        words(&rt, "review-count").as_deref(),
        Some("2 batches to review")
    );
    assert_eq!(
        server.count("PutBatchReview"),
        4,
        "one request for each press"
    );
}

#[test]
fn the_page_of_an_agent_shows_the_batches_and_the_count_and_no_review_controls() {
    let (mut rt, mut server) = started();
    two_batches(&mut rt, &mut server);
    act(&mut rt, vec![server.batches_action(false)]);
    assert!(!rt.state.app().state().activity.can_review);
    for prefix in ["a", "b"] {
        assert!(element(&rt, &bk("batch", AGENT, prefix)).is_some());
        for state in ["accepted", "needsreview", "unreviewed"] {
            assert!(
                element(&rt, &bk(&format!("review-{state}"), AGENT, prefix)).is_none(),
                "{prefix}: {state}"
            );
        }
    }
    assert_eq!(
        words(&rt, "review-count").as_deref(),
        Some("2 batches to review")
    );
}

#[test]
fn ops_with_batch_keys_and_no_header_make_a_row_with_no_number_note_or_review() {
    let (mut rt, mut server) = started();
    two_batches(&mut rt, &mut server);
    // The REST route writes ops under a batch key and no header: the live socket brings the ops and no batch frame.
    server.seq += 1;
    act(
        &mut rt,
        vec![common::server::remote(
            server.seq,
            "agent:rest",
            "rest1:0",
            update("blurb", json!({"text": "REST 0"})),
        )],
    );
    // The page waits a few seconds for the header before it says the row has none.
    act(
        &mut rt,
        vec![Action::Tick {
            now_ms: 1_700_000_000_000 + 5_000,
        }],
    );
    // Only the first lane is open by default: open this one if it is not the first.
    if element(&rt, &bk("heading", "agent:rest", "rest1")).is_none() {
        click(&mut rt, &lk("lane-head", "agent:rest"));
    }
    assert_eq!(
        words(&rt, &bk("heading", "agent:rest", "rest1")).as_deref(),
        Some("Batch without a number")
    );
    for kind in ["review", "review-accepted", "review-needsreview", "note"] {
        assert!(
            element(&rt, &bk(kind, "agent:rest", "rest1")).is_none(),
            "{kind}"
        );
    }
}

#[test]
fn a_reload_keeps_the_numbers_the_notes_and_the_review_states_and_offers_no_revert_for_batches_it_holds_no_ops_of()
 {
    let (mut old, mut server) = started();
    two_batches(&mut old, &mut server);
    click(&mut old, &bk("review-accepted", AGENT, "a"));
    server.serve(&mut old);
    // A page opened afterwards loads the file as it is and then the list the server keeps.
    let nodes = old.state.app().nodes().to_vec();
    let mut rt = window_with(nodes, &[]);
    open_activity(&mut rt);
    act(&mut rt, vec![server.batches_action(true)]);
    assert_eq!(
        tab_label(&rt).as_deref(),
        Some("Activity 1 batch to review"),
        "the count is the server's"
    );
    for (prefix, review, note) in [("a", "Accepted", NOTE_A), ("b", "Not reviewed", NOTE_B)] {
        assert!(
            inner(&rt, &bk("review", AGENT, prefix))
                .unwrap()
                .starts_with(review),
            "{prefix}: {review}"
        );
        let shown = words(&rt, &bk("note-text", AGENT, prefix)).unwrap();
        assert_eq!(
            shown.trim_matches(|c| c == '\u{201c}' || c == '\u{201d}'),
            note
        );
        assert!(
            element(&rt, &bk("revert", AGENT, prefix)).is_none(),
            "{prefix}: the page holds none of its ops"
        );
        assert_eq!(
            words(&rt, &bk("not-revertable", AGENT, prefix)).as_deref(),
            Some("Cannot be reverted from this page.")
        );
    }
    assert_eq!(
        words(&rt, &bk("heading", AGENT, "a")).as_deref(),
        Some("Batch 1"),
        "the numbers are the server's"
    );
}
