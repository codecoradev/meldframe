//! A client that is gone and starts again: the file is on the server, so a new app for the same actor loads it and holds
//! the same document as everyone else, and what lived only in the client (an edit that was never sent, the history of
//! undo) is gone. Nothing is recovered from the client, because nothing of the document is kept there (E8.5.4).

use meldframe_app_harness as support;

use meldframe_app::Action;
use support::World;

fn mv(id: &str, x: f64) -> Action {
    Action::Move {
        id: id.into(),
        x,
        y: 0.0,
    }
}

fn x_of(w: &World, i: usize, id: &str) -> f64 {
    w.app(i)
        .nodes()
        .iter()
        .find(|n| n.id == id)
        .expect("the node")
        .x
}

#[test]
fn a_client_that_starts_again_holds_the_document_the_server_has_with_every_edit_that_reached_it() {
    let mut w = World::new(64);
    let a = w.join("user:a", "ca", 1);
    let b = w.join("user:b", "cb", 2);
    w.pump_all();
    w.act(a, mv("t1", 10.0));
    w.act(b, mv("root", 7.0));
    w.pump_all();
    // The first client is gone: its link is cut and nothing of it is used again. A new app of the same actor starts from the
    // server's snapshot, as the shell does at launch.
    w.drop_link(a);
    let a2 = w.join("user:a", "ca2", 3);
    w.pump_all();
    let (nodes, seq) = w.room();
    assert_eq!(
        support::snap(w.app(a2).nodes()),
        support::snap(&nodes),
        "the same document as the server"
    );
    assert_eq!(w.app(a2).state().confirmed_seq, seq);
    assert!(w.app(a2).state().pending.is_empty());
    assert_eq!(
        x_of(&w, a2, "t1"),
        10.0,
        "its own edit before the crash is there"
    );
    assert_eq!(x_of(&w, a2, "root"), 7.0, "and so is the other editor's");
    assert_eq!(
        support::snap(w.app(a2).nodes()),
        support::snap(w.app(b).nodes())
    );
}

#[test]
fn an_edit_that_never_left_the_client_is_lost_and_the_server_document_is_whole() {
    let mut w = World::new(64);
    let a = w.join("user:a", "ca", 1);
    let b = w.join("user:b", "cb", 2);
    w.pump_all();
    w.drop_link(a);
    w.act(a, mv("t1", 10.0));
    assert_eq!(
        w.app(a).state().pending.len(),
        1,
        "queued in the client, never sent"
    );
    w.act(b, mv("root", 7.0));
    w.pump_all();
    // The client dies here. The server never had the edit and does not have it now.
    let a2 = w.join("user:a", "ca2", 3);
    w.pump_all();
    assert_eq!(
        x_of(&w, a2, "t1"),
        0.0,
        "the unsent edit died with the client"
    );
    assert_eq!(
        x_of(&w, a2, "root"),
        7.0,
        "the other editor's edit is there"
    );
    let (nodes, _) = w.room();
    assert_eq!(support::snap(w.app(a2).nodes()), support::snap(&nodes));
}

#[test]
fn the_history_of_undo_is_not_kept_but_the_new_client_edits_and_undoes_its_own_work() {
    let mut w = World::new(64);
    let a = w.join("user:a", "ca", 1);
    w.pump_all();
    w.act(a, mv("t1", 10.0));
    w.pump_all();
    w.drop_link(a);
    let a2 = w.join("user:a", "ca2", 3);
    w.pump_all();
    w.act(a2, Action::Undo {});
    w.pump_all();
    assert_eq!(
        x_of(&w, a2, "t1"),
        10.0,
        "the undo of an edit of the earlier client does nothing"
    );
    w.act(a2, mv("t1", 3.0));
    w.pump_all();
    w.act(a2, Action::Undo {});
    w.pump_all();
    assert_eq!(
        x_of(&w, a2, "t1"),
        10.0,
        "its own edit undoes, back to what the server had"
    );
    let (nodes, _) = w.room();
    assert_eq!(support::snap(w.app(a2).nodes()), support::snap(&nodes));
}
