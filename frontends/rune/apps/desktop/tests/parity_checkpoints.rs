//! The checkpoints of the Activity tab through the editor root's window (E8.3.12, the Rune counterpart of
//! `packages/web-panels/scripts/checkpoints-e2e.mjs`): the list read on load, Create checkpoint and what it says, a label the app layer
//! refuses, a reload that keeps the list, a Restore that works from the file the server keeps, a Revert that waits for its row, a post
//! that fails, and a second editor that is told of a row. The server is the scripted one of `common/server.rs`; Postgres, the server's
//! own rules (the run start it takes when an agent writes, its caps, who may create) and a second real client are not here. Headless on
//! Linux, the real app layer; no macOS window.

use activity_ui_rune::keys::{batch as bk, checkpoint as ck};
use meldframe_app::Action;
use meldframe_protocol::Node;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::activity::*;
use common::design::*;
use common::parity::*;
use common::server::Server;

/// A window with the tab open over a server that already holds `rows` and answers what the app asks on load.
fn opened(server: &mut Server, nodes: Option<Vec<Node>>) -> Rt {
    let mut rt = match nodes {
        Some(n) => window_with(n, &[]),
        None => window(&[]),
    };
    server.serve(&mut rt);
    open_activity(&mut rt);
    server.serve(&mut rt);
    rt
}

fn ids(rt: &Rt) -> Vec<String> {
    rt.state
        .app()
        .state()
        .checkpoints
        .iter()
        .map(|c| c.id.clone())
        .collect()
}

fn line(rt: &Rt) -> String {
    element(rt, "message-text")
        .and_then(|e| e.text)
        .unwrap_or_default()
}

fn name_of(rt: &Rt, id: &str) -> String {
    must(rt, &ck("checkpoint-name", id))
        .text
        .unwrap_or_default()
}

#[test]
fn the_list_is_read_on_load_the_run_start_shows_in_words_and_create_is_on_where_the_person_may() {
    let mut server = Server::new();
    server.add_row("runStart", None, Some("agent:scribe"), 0);
    let mut rt = window(&[]);
    assert_eq!(
        server.count("FetchCheckpoints"),
        0,
        "nothing has been answered yet"
    );
    server.serve(&mut rt);
    assert!(
        server.count("FetchCheckpoints") >= 1,
        "the app asked for the list when it connected, before the tab was opened"
    );
    open_activity(&mut rt);
    server.serve(&mut rt);
    let id = ids(&rt).remove(0);
    assert_eq!(name_of(&rt, &id), "Before scribe's run");
    assert!(must(&rt, "checkpoint-create").focusable, "Create is on");
    assert!(element(&rt, "checkpoint-create-why").is_none());
    // Where the server says the caller may not make one, the button is off and the panel says why.
    act(&mut rt, vec![server.checkpoints_action(false)]);
    assert!(!must(&rt, "checkpoint-create").focusable, "Create is off");
    assert!(element(&rt, "checkpoint-create-why").is_some());
}

#[test]
fn create_checkpoint_makes_a_manual_row_names_who_made_it_and_says_so() {
    let mut server = Server::new();
    server.add_row("runStart", None, Some("agent:scribe"), 0);
    let mut rt = opened(&mut server, None);
    click(&mut rt, "checkpoint-create");
    server.serve(&mut rt);
    assert_eq!(server.rows.len(), 2, "one row was made");
    assert_eq!(server.rows[1]["kind"], "manual");
    assert_eq!(rt.state.app().state().checkpoints.len(), 2);
    let made = rt.state.app().state().checkpoints[0].clone();
    assert_eq!(made.n, 2, "newest first");
    assert!(
        must(&rt, &ck("checkpoint-by", &made.id))
            .text
            .unwrap_or_default()
            .starts_with("Made by"),
        "the row says who made it"
    );
    assert_eq!(line(&rt), "Checkpoint made.");
    assert_eq!(must(&rt, "activity-message").role, "status");
}

/// A known gap, pinned and not fixed here: the panel has no field for a name (`activity-ui-rune/src/panel.rs`, "the field for one needs
/// the typed text path"), so the button always asks for a row with no label, where the legacy panel has a field of 128 characters that
/// is emptied when the row is made. What the app layer does with a label is asked below through the action itself.
#[test]
fn known_gap_create_checkpoint_has_no_name_field_and_sends_no_label() {
    let mut server = Server::new();
    let mut rt = opened(&mut server, None);
    let panel = must(&rt, "checkpoint-new");
    assert!(
        rt.elements().into_iter().all(|e| {
            !(e.path.starts_with(&format!("{}/", panel.path))
                && (e.role == "textbox" || e.role == "text_input"))
        }),
        "the gap closed: there is a field for the name"
    );
    click(&mut rt, "checkpoint-create");
    server.serve(&mut rt);
    assert_eq!(server.rows[0]["label"], Value::Null);
}

#[test]
fn a_typed_label_is_trimmed_by_the_app_layer_and_a_hidden_character_or_a_long_one_is_refused_unsent()
 {
    let mut server = Server::new();
    let mut rt = opened(&mut server, None);
    act(
        &mut rt,
        vec![Action::CreateCheckpoint {
            label: "  after the hero  ".into(),
        }],
    );
    server.serve(&mut rt);
    assert_eq!(server.rows[0]["label"], "after the hero");
    let id = ids(&rt).remove(0);
    assert_eq!(name_of(&rt, &id), "after the hero");
    // A label with a right-to-left override, and one of 200 characters, are refused before anything is sent.
    for label in ["pay\u{202e}now".to_owned(), "x".repeat(200)] {
        let posts = server.count("PostCheckpoint");
        act(&mut rt, vec![Action::CreateCheckpoint { label }]);
        server.serve(&mut rt);
        assert_eq!(server.count("PostCheckpoint"), posts, "nothing was sent");
        assert_eq!(server.rows.len(), 1, "nothing was made");
        // The words of a refusal depend on what the panel's own press asked for last, and this action did not come from a press, so
        // the panel reads the code with its review words: a label can only be refused through the action, never through the panel.
        assert!(!line(&rt).is_empty(), "the refusal is said");
    }
}

#[test]
fn a_reload_keeps_the_list_in_the_same_order_newest_first() {
    let mut server = Server::new();
    server.add_row("runStart", None, Some("agent:scribe"), 0);
    let mut first = opened(&mut server, None);
    for label in ["after the hero", "after the card"] {
        act(
            &mut first,
            vec![Action::CreateCheckpoint {
                label: label.into(),
            }],
        );
        server.serve(&mut first);
    }
    let before = ids(&first);
    assert_eq!(before, ["3", "2", "1"]);
    let mut server_again = Server::new();
    server_again.rows = server.rows.clone();
    let again = opened(&mut server_again, None);
    assert_eq!(ids(&again), before);
    for id in &before {
        assert_eq!(name_of(&again, id), name_of(&first, id));
    }
}

fn nodes_with_heading(text: &str) -> Vec<Node> {
    let mut nodes = file();
    nodes.push(
        serde_json::from_value(
            json!({"id": "heading", "type": "text", "name": "Heading", "parentId": "root",
            "x": 300, "y": 300, "w": 200, "h": 30, "text": text}),
        )
        .expect("a node"),
    );
    nodes
}

#[test]
fn a_restore_after_a_reload_works_from_the_file_the_server_keeps_at_the_checkpoint_and_one_undo_takes_it_back()
 {
    let mut server = Server::new();
    let n = server.add_row("manual", Some("after the hero"), None, 0);
    let mut rt = opened(&mut server, Some(nodes_with_heading(T1)));
    assert_eq!(field(&rt, "heading", "text"), T1);
    // The server keeps the file as it was at the row: this page's file with the heading as it was then. The page has no record of that.
    let mut kept = serde_json::to_value(rt.state.app().base()).expect("the file as JSON");
    for node in kept.as_array_mut().expect("a list of nodes") {
        if node["id"] == "heading" {
            node["text"] = json!(T0);
        }
    }
    server
        .files
        .insert(n, serde_json::from_value(kept).expect("nodes"));
    let id = ids(&rt).remove(0);
    click(&mut rt, &ck("restore", &id));
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    assert_eq!(server.count("FetchCheckpointState"), 1);
    assert_eq!(
        field(&rt, "heading", "text"),
        T0,
        "the file is as the server kept it"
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
    assert_eq!(field(&rt, "heading", "text"), T1, "one undo took it back");
}

#[test]
fn a_revert_waits_for_its_row_a_held_post_changes_nothing_and_it_goes_ahead_once_the_row_is_made() {
    let mut server = Server::new();
    let mut rt = opened(&mut server, None);
    two_batches(&mut rt, &mut server);
    server.hold_posts = true;
    click(&mut rt, &bk("revert", AGENT, "b"));
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    assert_eq!(server.held.len(), 1, "the post is held");
    let sent = ops(&rt).len();
    assert_eq!(
        field(&rt, "heading", "text"),
        T1,
        "nothing changed before the row"
    );
    assert_eq!(ops(&rt).len(), sent);
    let rows = server.rows.len();
    server.release(&mut rt);
    assert_eq!(field(&rt, "heading", "text"), T0, "the revert went ahead");
    assert_eq!(server.rows.len(), rows, "the row was made first, once");
    let newest = ids(&rt).remove(0);
    assert_eq!(name_of(&rt, &newest), "Before reverting scribe's batch");
}

#[test]
fn a_post_that_fails_refuses_the_revert_in_words_and_changes_nothing_and_trying_again_works() {
    let mut server = Server::new();
    let mut rt = opened(&mut server, None);
    two_batches(&mut rt, &mut server);
    server.fail_posts = Some("unavailable");
    click(&mut rt, &bk("revert", AGENT, "b"));
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    assert!(line(&rt).contains("nothing was changed"), "{}", line(&rt));
    assert_eq!(field(&rt, "heading", "text"), T1);
    assert!(rt.state.app().state().checkpoints.is_empty());
    server.fail_posts = None;
    click(&mut rt, &bk("revert", AGENT, "b"));
    click(&mut rt, "question-yes");
    server.serve(&mut rt);
    assert_eq!(
        field(&rt, "heading", "text"),
        T0,
        "the second try went through"
    );
}

#[test]
fn a_row_made_in_one_editor_arrives_in_the_other_by_the_live_socket_without_asking_for_the_list_again()
 {
    let mut one = Server::new();
    one.add_row("runStart", None, Some("agent:scribe"), 0);
    let mut first = opened(&mut one, None);
    let mut two = Server::new();
    two.rows = one.rows.clone();
    let mut second = opened(&mut two, None);
    assert_eq!(ids(&first), ids(&second), "the same list");
    let asked = two.count("FetchCheckpoints");
    act(
        &mut first,
        vec![Action::CreateCheckpoint {
            label: format!("shared {}", 7),
        }],
    );
    one.serve(&mut first);
    let row = one.rows.last().cloned().expect("the row");
    act(
        &mut second,
        vec![common::design::action(
            json!({"type": "frame", "nowMs": 1_700_000_000_000u64,
            "frame": {"type": "checkpoint", "checkpoint": row}}),
        )],
    );
    two.serve(&mut second);
    assert_eq!(ids(&first), ids(&second), "the same list in both");
    assert_eq!(name_of(&second, &ids(&second)[0]), "shared 7");
    assert_eq!(
        two.count("FetchCheckpoints"),
        asked,
        "the second editor did not ask for the list again"
    );
}
