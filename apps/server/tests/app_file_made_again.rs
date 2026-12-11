//! A file that is deleted and made again under the same name counts from above its old head (ADR-0029). The real app,
//! driven by the shell of the tests against the real in-memory server, recovers in every order the clients can meet it
//! in, and no marker becomes a loop: the number of subscribes each client sends is bounded and asserted.

use meldframe_app::{Action, Connection, CreateKind, Effect};
use meldframe_app_harness as support;
use meldframe_host::{Op, Principal};
use meldframe_module::Policy;
use meldframe_protocol::Command;
use support::{FILE, WS, World, node};

fn who(actor: &str) -> Principal {
    Principal::new(WS, actor)
}

fn delete_the_file(w: &mut World) {
    w.server
        .delete_file(&who("user:owner"), FILE, Policy::Auto)
        .expect("the file is deleted");
}

/// A frame added to the file by `actor`; the number the server gave it.
fn write(w: &mut World, actor: &str, key: &str, id: &str) -> u64 {
    let command = Command::AddNode {
        node: node(id, "frame", None),
        index: None,
    };
    let done = w
        .server
        .submit_tool("paint", FILE, &who(actor), vec![Op::new(key, command)])
        .expect("the write is accepted");
    done[0].seq
}

/// The numbers the client asked the shell to subscribe from, from effect number `from` on.
fn asked(w: &World, i: usize, from: usize) -> Vec<u64> {
    w.clients[i].effects[from..]
        .iter()
        .filter_map(|e| match e {
            Effect::Subscribe { after_seq } => Some(*after_seq),
            _ => None,
        })
        .collect()
}

/// Deliver what the server has queued until nothing is left, at most `rounds` times (so a loop ends the test).
fn settle(w: &mut World, i: usize, rounds: usize) {
    for _ in 0..rounds {
        if w.pump(i) == 0 {
            return;
        }
    }
    panic!("the client was still being sent frames after {rounds} rounds");
}

fn ids(w: &World, i: usize) -> Vec<String> {
    let mut v: Vec<String> = w.app(i).nodes().iter().map(|n| n.id.clone()).collect();
    v.sort();
    v
}

#[test]
fn an_old_client_that_reconnects_after_its_file_was_deleted_and_made_again_recovers_without_a_loop()
{
    let mut w = World::new(64);
    let a = w.join("user:a", "ca", 1);
    w.pump_all();
    // The old file's head is 3 for a client that is caught up.
    assert_eq!(write(&mut w, "agent:claude", "old1", "o1"), 3);
    w.pump_all();
    assert_eq!(w.app(a).state().confirmed_seq, 3);
    // The connection is lost; the file is deleted and made again by someone else, and the new file's ops are 5 and 6.
    w.drop_link(a);
    delete_the_file(&mut w);
    assert_eq!(write(&mut w, "agent:claude", "new1", "m1"), 5);
    assert_eq!(write(&mut w, "agent:claude", "new2", "m2"), 6);
    let before = w.clients[a].effects.len();
    // The backoff is over: the app subscribes from its own number, 3, and is answered with the marker at the floor.
    let now = w.now;
    w.act(a, Action::Reconnect { now_ms: now });
    settle(&mut w, a, 8);
    assert_eq!(
        asked(&w, a, before),
        [3, 4],
        "one subscribe for the marker, from the floor"
    );
    assert_eq!(
        ids(&w, a),
        ["m1", "m2"],
        "the new file, and nothing of the old one"
    );
    w.assert_converged();
    assert_eq!(w.app(a).state().connection, Connection::Live);
}

#[test]
fn a_client_whose_connection_never_dropped_is_sent_the_same_way_to_the_new_file() {
    // The stream of the old file is still open when the file is deleted and made again (the shell has not closed it yet).
    let mut w = World::new(64);
    let a = w.join("user:a", "ca", 1);
    w.pump_all();
    assert_eq!(write(&mut w, "agent:claude", "old1", "o1"), 3);
    w.pump_all();
    delete_the_file(&mut w);
    assert_eq!(write(&mut w, "agent:claude", "new1", "m1"), 5);
    let before = w.clients[a].effects.len();
    settle(&mut w, a, 8);
    // The hub of the old file caught up with the new one, so its streams were told to resubscribe: from the number the app
    // holds, which the server cannot continue, and then from the floor.
    assert_eq!(asked(&w, a, before), [3, 4]);
    assert_eq!(ids(&w, a), ["m1"]);
    w.assert_converged();
}

#[test]
fn a_client_that_loads_a_deleted_name_starts_at_its_floor_and_its_first_op_has_no_gap() {
    let mut w = World::new(64);
    delete_the_file(&mut w);
    // What a read of the deleted name says: the empty file at the floor (the head was 2).
    assert_eq!(w.server.open(WS, FILE).unwrap(), 3);
    let c = w.join("user:c", "cc", 1);
    assert_eq!(w.app(c).state().confirmed_seq, 3);
    assert!(w.app(c).nodes().is_empty());
    let sent_so_far = w.clients[c].effects.len();
    w.act(c, Action::create_node(CreateKind::Frame, 0.0, 0.0, None));
    assert!(
        w.clients[c].effects[sent_so_far..]
            .iter()
            .any(|e| matches!(e, Effect::SendOps { .. }))
    );
    settle(&mut w, c, 8);
    assert_eq!(
        w.app(c).state().confirmed_seq,
        4,
        "the first op is the floor plus one"
    );
    assert_eq!(
        asked(&w, c, 0),
        [3],
        "the app subscribed once and was never sent a marker"
    );
    w.assert_converged();
}

#[test]
fn a_client_that_loaded_a_deleted_name_at_0_before_the_file_was_made_again_recovers() {
    // A copy from before the floor was told to anyone: the empty file at 0 (what a 404 said), read while the name was free.
    let mut w = World::new(64);
    delete_the_file(&mut w);
    assert_eq!(write(&mut w, "agent:claude", "new1", "m1"), 4);
    let c = w.join_loaded("user:c", "cc", 1, Vec::new(), 0);
    settle(&mut w, c, 8);
    assert_eq!(
        asked(&w, c, 0),
        [0, 3],
        "from its number, then from the marker's, and no more"
    );
    assert_eq!(ids(&w, c), ["m1"]);
    w.assert_converged();
}

#[test]
fn a_stream_subscribed_to_a_missing_name_gets_the_first_op_of_the_new_file_with_no_marker() {
    let mut w = World::new(64);
    // A client of the old file is still subscribed (its hub counts from the old head) when the file goes.
    let a = w.join("user:a", "ca", 1);
    w.pump_all();
    delete_the_file(&mut w);
    // Another client opens the free name and subscribes from its floor, joining the hub that outlived the delete.
    assert_eq!(w.server.open(WS, FILE).unwrap(), 3);
    let c = w.join("user:c", "cc", 2);
    // The first op of the new file is the floor plus one; the hub of the name was behind it and has caught up.
    assert_eq!(write(&mut w, "agent:claude", "new1", "m1"), 4);
    settle(&mut w, c, 8);
    assert_eq!(asked(&w, c, 0), [3], "no marker, no second subscribe");
    assert_eq!(ids(&w, c), ["m1"]);
    assert_eq!(w.app(c).state().confirmed_seq, 4);
    // The client that was subscribed to the old file is the one that is told, and it ends on the new file too.
    settle(&mut w, a, 8);
    assert_eq!(ids(&w, a), ["m1"]);
    w.assert_converged();
}
