//! ADR-0029: a file that is deleted and made again under the same name is a new file whose numbers continue above the old
//! head, so nothing a client holds of the old file (a `seq` to replay from, an `ifSeq` guard) can pass against the new one.
//! The rules are the store's `seq_floor`, the room's `ifSeq` floor, and the pieces a delete gives back: the approval a
//! failed delete spent, the rate a create counts, the activity log of the room.

use meldframe_host::approvals::{ApprovalState, Approvals, Verdict};
use meldframe_host::{
    Admission, Gate, MemoryStore, NewOp, Op, Principal, Refusal, Room, RoomError, Store,
};
use meldframe_module::Policy;
use meldframe_protocol::Command;

fn add(id: &str) -> Op {
    let node = serde_json::from_value(serde_json::json!({"id": id, "type": "frame"})).unwrap();
    Op::new(format!("k-{id}"), Command::AddNode { node, index: None })
}

fn admit(op: Op) -> Admission {
    Gate::new()
        .submit(&Principal::new("ws_1", "agent:a"), vec![op])
        .unwrap()
        .admitted
        .remove(0)
}

fn new_op(n: u32) -> NewOp {
    NewOp {
        actor: "agent:a".into(),
        key: format!("k{n}"),
        command: Command::RemoveNode {
            id: format!("n{n}"),
        },
    }
}

#[test]
fn a_deleted_files_floor_is_one_above_its_head_and_a_new_file_counts_from_it() {
    let mut store = MemoryStore::new();
    assert_eq!(store.seq_floor("a").unwrap(), 0, "a file nobody wrote");
    for n in 1..=3 {
        store.append("a", new_op(n)).unwrap();
    }
    assert_eq!(
        store.seq_floor("a").unwrap(),
        0,
        "a file that was never deleted"
    );
    store.remove_room("a").unwrap();
    // One number is skipped, so a client that had read the whole old file (3) is still below the floor.
    assert_eq!(store.seq_floor("a").unwrap(), 4);
    assert_eq!(
        store.latest_seq("a").unwrap(),
        4,
        "the head of a name with no file is its floor: the log is empty and the next op follows it"
    );
    assert_eq!(
        store.ops_after("a", 0, 10).unwrap().len(),
        0,
        "the log itself is empty"
    );
    let first = store.append("a", new_op(1)).unwrap();
    assert_eq!(first.seq, 5, "above the floor, not from 1");
    assert_eq!(
        store.seq_floor("a").unwrap(),
        4,
        "the floor of a live file is where it began"
    );
    let seqs: Vec<u64> = store
        .ops_after("a", 0, 10)
        .unwrap()
        .iter()
        .map(|o| o.seq)
        .collect();
    assert_eq!(seqs, [5]);
    // Another file is not touched, and a third generation climbs again.
    assert_eq!(store.seq_floor("b").unwrap(), 0);
    store.append("a", new_op(2)).unwrap();
    store.remove_room("a").unwrap();
    assert_eq!(store.seq_floor("a").unwrap(), 7);
    assert_eq!(store.append("a", new_op(1)).unwrap().seq, 8);
}

#[test]
fn a_file_deleted_with_no_ops_leaves_no_floor() {
    let mut store = MemoryStore::new();
    assert!(store.ensure_room("a", 1));
    store.remove_room("a").unwrap();
    assert_eq!(store.seq_floor("a").unwrap(), 0);
    assert_eq!(store.append("a", new_op(1)).unwrap().seq, 1);
}

#[test]
fn an_if_seq_of_the_old_file_conflicts_on_the_new_one() {
    let mut old = Room::open("ws_1", "f", MemoryStore::new()).unwrap();
    old.accept(admit(add("n"))).unwrap();
    old.accept(admit(add("m"))).unwrap();
    let held = old.seq();
    assert_eq!(held, 2);
    let mut store = old.into_store();
    store.remove_room("f").unwrap();
    let mut new = Room::open("ws_1", "f", store).unwrap();
    new.accept(admit(add("n"))).unwrap();
    assert_eq!(new.seq(), 4, "above the old head");
    // A read of the old file (seq 2) names a node that the new file made: it is not the node that was read.
    let guarded = Op::new(
        "g",
        Command::UpdateNode {
            id: "n".into(),
            patch: serde_json::from_value(serde_json::json!({"name": "x"})).unwrap(),
        },
    )
    .with_if_seq(held);
    match new.accept(admit(guarded)) {
        Err(RoomError::Refused(Refusal::Conflict { node_id })) => assert_eq!(node_id, "n"),
        other => panic!("expected a conflict, got {other:?}"),
    }
    // A guard taken from the new file passes.
    let fresh = Op::new(
        "g2",
        Command::UpdateNode {
            id: "n".into(),
            patch: serde_json::from_value(serde_json::json!({"name": "y"})).unwrap(),
        },
    )
    .with_if_seq(new.seq());
    assert!(new.accept(admit(fresh)).is_ok());
}

fn agent() -> Principal {
    Principal::new("ws_1", "agent:a")
}

fn required(
    r: Result<meldframe_host::approvals::Spent, meldframe_host::approvals::ApprovalRefusal>,
) -> String {
    match r {
        Err(meldframe_host::approvals::ApprovalRefusal::Required { id }) => id,
        other => panic!("expected approval_required, got {other:?}"),
    }
}

#[test]
fn an_approval_that_a_failed_delete_spent_is_given_back() {
    let mut approvals = Approvals::new(100);
    let id = required(approvals.begin_file_delete(&agent(), "f1", Policy::Ask, 10));
    approvals
        .decide(&id, Verdict::Approve, "person:ana", 20)
        .unwrap();
    let spent = approvals
        .begin_file_delete(&agent(), "f1", Policy::Ask, 30)
        .unwrap();
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Consumed);
    // The store said no: the person's answer is not burnt, and the retry goes through.
    approvals.unspend(spent);
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Approved);
    let again = approvals
        .begin_file_delete(&agent(), "f1", Policy::Ask, 31)
        .unwrap();
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Consumed);
    // Giving back twice, or after another state, changes nothing.
    approvals.unspend(again);
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Approved);
    let nothing = approvals
        .begin_file_delete(&agent(), "f9", Policy::Auto, 32)
        .unwrap();
    approvals.unspend(nothing);
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Approved);
}

#[test]
fn an_auto_delete_that_spent_a_covering_approval_gives_it_back_too() {
    let mut approvals = Approvals::new(100);
    let id = required(approvals.begin_file_delete(&agent(), "f1", Policy::Ask, 10));
    approvals
        .decide(&id, Verdict::Approve, "person:ana", 20)
        .unwrap();
    let spent = approvals
        .begin_file_delete(&agent(), "f1", Policy::Auto, 21)
        .unwrap();
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Consumed);
    approvals.unspend(spent);
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Approved);
}

#[test]
fn deleting_a_file_denies_the_open_approvals_of_that_file_for_every_actor() {
    let mut approvals = Approvals::new(100);
    let op = Op::new("k", Command::RemoveNode { id: "n".into() });
    let other = Principal::new("ws_1", "agent:b");
    let pending = approvals.request(&agent(), "gone", &op, 10).unwrap();
    let approved = approvals.request(&other, "gone", &op, 10).unwrap();
    approvals
        .decide(&approved, Verdict::Approve, "person:ana", 11)
        .unwrap();
    let delete = required(approvals.begin_file_delete(&agent(), "gone", Policy::Ask, 12));
    let elsewhere = approvals.request(&agent(), "kept", &op, 10).unwrap();
    let ws2 = approvals
        .request(&Principal::new("ws_2", "agent:a"), "gone", &op, 10)
        .unwrap();
    assert_eq!(approvals.deny_open_in_file("ws_1", "gone", 30), 3);
    for id in [&pending, &approved, &delete] {
        assert_eq!(
            approvals.get(id).unwrap().state,
            ApprovalState::Denied,
            "{id}"
        );
    }
    for id in [&elsewhere, &ws2] {
        assert_eq!(
            approvals.get(id).unwrap().state,
            ApprovalState::Pending,
            "{id}"
        );
    }
    assert!(
        approvals.pending("ws_1").iter().all(|a| a.file != "gone"),
        "no row of the deleted file is listed"
    );
    // A file made again under the name is not covered by what was approved for the old one: the same op meets the
    // denial (as any denied op does for twice the ttl), never the approval, which nothing can spend.
    let again = approvals.request(&other, "gone", &op, 31).unwrap();
    assert_eq!(again, approved);
    assert_eq!(approvals.get(&again).unwrap().state, ApprovalState::Denied);
    // Once the denial is forgotten the op asks afresh, with an approval of its own.
    approvals.prune(10_000);
    let fresh = approvals.request(&other, "gone", &op, 10_000).unwrap();
    assert_ne!(fresh, approved);
    assert_eq!(approvals.get(&fresh).unwrap().state, ApprovalState::Pending);
    assert_eq!(approvals.deny_open_in_file("ws_1", "gone", 10_001), 1);
    assert_eq!(approvals.deny_open_in_file("ws_1", "never", 10_001), 0);
}

#[test]
fn a_call_that_writes_no_op_counts_in_the_workspaces_minute() {
    static NOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(60_000);
    fn clock() -> u64 {
        NOW.load(std::sync::atomic::Ordering::SeqCst)
    }
    let mut gate = Gate::new().ops_per_minute(3, clock);
    assert_eq!(gate.charge_call("ws_1"), Ok(()));
    assert_eq!(gate.charge_call("ws_1"), Ok(()));
    // An op is one of the same three.
    gate.submit(&agent(), vec![add("n")]).unwrap();
    match gate.charge_call("ws_1") {
        Err(Refusal::RateExceeded {
            limit: 3,
            retry_after_ms,
        }) => {
            assert_eq!(retry_after_ms, 60_000, "to the end of the minute");
        }
        other => panic!("expected the rate, got {other:?}"),
    }
    // A refused call counted nothing, so the count stays at the limit and another workspace has its own.
    assert!(gate.charge_call("ws_1").is_err());
    assert_eq!(gate.charge_call("ws_2"), Ok(()));
    // The next minute starts again, and the call did not touch the total quota or the storage.
    NOW.store(120_000, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(gate.charge_call("ws_1"), Ok(()));
    assert_eq!(gate.storage_used("ws_2"), 0);
    // A gate with no rate counts nothing.
    let mut free = Gate::new();
    for _ in 0..1000 {
        assert_eq!(free.charge_call("ws_1"), Ok(()));
    }
}
