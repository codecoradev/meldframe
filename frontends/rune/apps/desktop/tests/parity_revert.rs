//! Revert and Restore of the Activity tab through the editor root's window (E8.3.12, the Rune counterpart of the revert and restore
//! checks of `packages/web-panels/scripts/activity-e2e.mjs`): a Revert puts back what its agent wrote last and leaves the person's own
//! change and the later batch alone, one undo takes it back, a Restore brings the file to a checkpoint as new changes of the person and
//! one undo takes that back too, and the focus after each. The server is the scripted one of `common/server.rs`. Headless on Linux,
//! the real app layer; no real server and no macOS window.

use activity_ui_rune::keys::{batch as bk, checkpoint as ck};
use meldframe_app::Action;
use rune::Key;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::activity::*;
use common::design::*;
use common::parity::*;
use common::server::Server;

/// The state of the file as the legacy script reads it: the heading's text and place, the hero's fill, the blurb and the card.
fn file_now(rt: &Rt) -> Value {
    json!({"text": field(rt, "heading", "text"), "x": field(rt, "heading", "x"), "fill": field(rt, "hero", "fill"),
        "blurb": field(rt, "blurb", "text"), "card": node(rt, "card").is_some()})
}

/// Batches 1 and 2, the person's own colour on the hero, and a third batch that adds a card and rewrites the blurb.
fn with_the_person_and_a_third_batch() -> (Rt, Server) {
    let (mut rt, mut server) = started();
    two_batches(&mut rt, &mut server);
    // The person recolours the hero by hand in the Design tab.
    act(
        &mut rt,
        vec![Action::Select {
            ids: vec!["hero".into()],
        }],
    );
    click(&mut rt, "tab-design");
    enter(&mut rt, "prop-fill", PERSON_FILL);
    press(&mut rt, Key::Enter);
    server.serve(&mut rt);
    open_activity(&mut rt);
    server.serve(&mut rt);
    let card = add(
        json!({"id": "card", "type": "frame", "name": "Card", "parentId": "hero", "x": 32, "y": 150, "w": 160, "h": 48, "fill": "#e5e7eb"}),
    );
    server.batch(
        &mut rt,
        3,
        AGENT,
        "c",
        Some("Adds a card."),
        vec![
            card,
            update("blurb", json!({"text": "Written by the third batch"})),
        ],
    );
    (rt, server)
}

fn as_before() -> Value {
    json!({"text": T1, "x": 80.0, "fill": PERSON_FILL, "blurb": "Written by the third batch", "card": true})
}

fn line(rt: &Rt) -> String {
    element(rt, "message-text")
        .and_then(|e| e.text)
        .unwrap_or_default()
}

#[test]
fn revert_of_the_second_batch_puts_back_what_its_agent_wrote_last_and_leaves_the_person_and_the_third_batch_and_one_undo_takes_it_back()
 {
    let (mut rt, mut server) = with_the_person_and_a_third_batch();
    assert_eq!(file_now(&rt), as_before(), "the file before the revert");
    click(&mut rt, &bk("revert", AGENT, "b"));
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    // The row the revert waits for was made first, and the revert went ahead once it was.
    assert_eq!(server.count("PostCheckpoint"), 1);
    assert_eq!(server.rows[0]["kind"], "beforeRevert");
    assert_eq!(
        file_now(&rt),
        json!({"text": T0, "x": 32.0, "fill": PERSON_FILL, "blurb": "Written by the third batch", "card": true}),
        "the heading goes back, the hero keeps the green of the person, the third batch stays"
    );
    assert!(
        line(&rt).starts_with("Reverted"),
        "the line says so: {}",
        line(&rt)
    );
    assert!(
        rt.state
            .app()
            .state()
            .checkpoints
            .iter()
            .any(|c| c.label.is_none() && c.about.as_ref().is_some_and(|a| a.actor == AGENT)),
        "a row before reverting scribe's batch"
    );
    undo_key(&mut rt);
    assert_eq!(
        file_now(&rt),
        as_before(),
        "one undo took the whole revert back"
    );
}

#[test]
fn restore_after_a_revert_appends_changes_touches_nothing_but_what_differs_and_one_undo_takes_it_back()
 {
    let (mut rt, mut server) = with_the_person_and_a_third_batch();
    // A fourth batch recolours the card; reverting it makes the row that holds the card yellow.
    server.batch(
        &mut rt,
        4,
        AGENT,
        "d",
        Some("Recolours the card."),
        vec![update("card", json!({"fill": "#facc15"}))],
    );
    click(&mut rt, &bk("revert", AGENT, "d"));
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    assert_eq!(
        field(&rt, "card", "fill"),
        "#e5e7eb",
        "the card is grey again"
    );
    let others = file_now(&rt);
    let newest = rt.state.app().state().checkpoints[0].clone();
    assert!(newest.label.is_none() && newest.about.as_ref().is_some_and(|a| a.actor == AGENT));
    let sent_before = ops(&rt).len();
    click(&mut rt, &ck("restore", &newest.id));
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    assert_eq!(
        focused(&rt).as_deref(),
        Some(ck("restore", &newest.id).as_str()),
        "the focus is back on Restore of that checkpoint after the restore was confirmed"
    );
    assert_eq!(
        field(&rt, "card", "fill"),
        "#facc15",
        "the file is as it was at the row"
    );
    assert_eq!(file_now(&rt), others, "nothing but the card changed");
    assert!(
        ops(&rt).len() > sent_before,
        "new changes at the end of the log"
    );
    assert!(line(&rt).starts_with("Restored"), "{}", line(&rt));
    assert!(
        rt.state
            .app()
            .state()
            .checkpoints
            .iter()
            .any(|c| format!("{:?}", c.kind) == "BeforeRestore"),
        "a row before the restore"
    );
    undo_key(&mut rt);
    assert_eq!(
        field(&rt, "card", "fill"),
        "#e5e7eb",
        "one undo took the restore back"
    );
    assert!(rt.state.app().state().confirm.is_none());
}

/// A known gap, pinned and not fixed here: the legacy page puts the focus back on Revert of the batch after the revert was confirmed
/// (`activity-e2e.mjs`). The editor root puts it on the first review button of the same batch instead, though Revert is still on the
/// card (the batch is only marked as no longer in effect) and a Restore, confirmed the same way, does give the focus back to its button.
/// The focus stays inside the batch's own card, so it is not lost to the page. The follow-up is to find why the hand-back that works
/// for a Cancel, an Escape and a confirmed Restore does not for a confirmed Revert.
#[test]
fn known_gap_after_a_confirmed_revert_the_focus_is_on_a_review_button_of_the_batch_and_not_on_revert()
 {
    let (mut rt, mut server) = with_the_person_and_a_third_batch();
    let revert = bk("revert", AGENT, "b");
    click(&mut rt, &revert);
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    assert!(
        element(&rt, &revert).is_some(),
        "Revert is still on the card"
    );
    let focus = focused(&rt).expect("something has the focus");
    assert_ne!(focus, revert, "the gap closed: the focus is back on Revert");
    assert_eq!(focus, bk("review-accepted", AGENT, "b"));
    assert!(
        inside(&must(&rt, &focus), &must(&rt, &bk("batch", AGENT, "b"))),
        "it is inside the card of the batch that was reverted"
    );
}
