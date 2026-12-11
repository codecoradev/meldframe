//! ADR-0029: what the host gives a file delete: the approval of an agent's delete, the quota it frees, the
//! in-memory store's rooms and the code of a full workspace.

use meldframe_host::approvals::{ApprovalRefusal, ApprovalState, Approvals, Verdict};
use meldframe_host::{Gate, MemoryStore, NewOp, Op, Principal, Refusal, Store};
use meldframe_module::Policy;
use meldframe_protocol::Command;
use std::sync::{Arc, Mutex};

fn agent() -> Principal {
    Principal::new("ws_1", "agent:a")
}

fn required(r: Result<(), ApprovalRefusal>) -> String {
    match r {
        Err(ApprovalRefusal::Required { id }) => id,
        other => panic!("expected approval_required, got {other:?}"),
    }
}

#[test]
fn an_agents_file_delete_waits_for_a_person_and_is_admitted_once() {
    let mut approvals = Approvals::new(100);
    let id = required(approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 10));
    // Asking again is the same approval, not a second one.
    assert_eq!(
        required(approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 11)),
        id
    );
    assert_eq!(approvals.pending("ws_1").len(), 1);
    let a = approvals.get(&id).unwrap();
    assert_eq!((a.file.as_str(), a.node_id.as_str()), ("f1", "f1"));
    assert_eq!(a.kind.as_str(), "remove_file");
    assert_eq!(a.key, Approvals::FILE_DELETE_KEY);
    approvals
        .decide(&id, Verdict::Approve, "person:ana", 20)
        .unwrap();
    assert_eq!(
        approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 30),
        Ok(())
    );
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Consumed);
    // The approval was one delete: the next one asks again, with an approval of its own.
    let next = required(approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 31));
    assert_ne!(next, id);
}

#[test]
fn an_approval_covers_one_file_one_actor_and_one_workspace() {
    let mut approvals = Approvals::new(100);
    let id = required(approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 10));
    approvals
        .decide(&id, Verdict::Approve, "person:ana", 20)
        .unwrap();
    let other_file = approvals.submit_file_delete(&agent(), "f2", Policy::Ask, 21);
    assert!(matches!(other_file, Err(ApprovalRefusal::Required { .. })));
    let other_actor =
        approvals.submit_file_delete(&Principal::new("ws_1", "agent:b"), "f1", Policy::Ask, 21);
    assert!(matches!(other_actor, Err(ApprovalRefusal::Required { .. })));
    let other_ws =
        approvals.submit_file_delete(&Principal::new("ws_2", "agent:a"), "f1", Policy::Ask, 21);
    assert!(matches!(other_ws, Err(ApprovalRefusal::Required { .. })));
    assert_eq!(
        approvals.get(&id).unwrap().state,
        ApprovalState::Approved,
        "untouched"
    );
}

#[test]
fn a_denied_and_an_expired_file_delete_say_so() {
    let mut approvals = Approvals::new(100);
    let id = required(approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 10));
    approvals
        .decide(&id, Verdict::Deny, "person:ana", 20)
        .unwrap();
    let denied = approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 21);
    assert_eq!(denied, Err(ApprovalRefusal::Denied { id }));
    let id2 = required(approvals.submit_file_delete(&agent(), "f2", Policy::Ask, 10));
    let expired = approvals.submit_file_delete(&agent(), "f2", Policy::Ask, 500);
    assert!(
        matches!(
            expired,
            Err(ApprovalRefusal::Expired { .. }) | Err(ApprovalRefusal::Required { .. })
        ),
        "{expired:?}"
    );
    assert_ne!(id2, "");
}

#[test]
fn auto_needs_no_approval_and_deny_opens_none() {
    let mut approvals = Approvals::new(100);
    assert_eq!(
        approvals.submit_file_delete(&agent(), "f1", Policy::Auto, 10),
        Ok(())
    );
    assert!(approvals.pending("ws_1").is_empty());
    let denied = approvals.submit_file_delete(&agent(), "f1", Policy::Deny, 10);
    match denied {
        Err(ApprovalRefusal::Refused(Refusal::Forbidden { .. })) => {}
        other => panic!("expected forbidden, got {other:?}"),
    }
    assert!(
        approvals.pending("ws_1").is_empty(),
        "a forbidden delete opens no approval"
    );
}

#[test]
fn an_auto_delete_spends_an_approval_that_covers_it() {
    let mut approvals = Approvals::new(100);
    let id = required(approvals.submit_file_delete(&agent(), "f1", Policy::Ask, 10));
    approvals
        .decide(&id, Verdict::Approve, "person:ana", 20)
        .unwrap();
    assert_eq!(
        approvals.submit_file_delete(&agent(), "f1", Policy::Auto, 21),
        Ok(())
    );
    assert_eq!(approvals.get(&id).unwrap().state, ApprovalState::Consumed);
}

#[test]
fn release_gives_a_deleted_files_ops_and_bytes_back_to_the_workspace() {
    let mut gate = Gate::new();
    let ops: Vec<Op> = (0..3)
        .map(|i| {
            let node = serde_json::from_value(
                serde_json::json!({"id": format!("n{i}"), "type": "frame", "parentId": null}),
            )
            .unwrap();
            Op::new(format!("k{i}"), Command::AddNode { node, index: None })
        })
        .collect();
    gate.submit(&agent(), ops).unwrap();
    let (used, stored) = (gate.used("ws_1"), gate.storage_used("ws_1"));
    assert_eq!(used, 3);
    assert!(stored > 0);
    gate.release("ws_1", 2, stored / 2);
    assert_eq!(
        (gate.used("ws_1"), gate.storage_used("ws_1")),
        (1, stored - stored / 2)
    );
    gate.release("ws_1", 99, u64::MAX);
    assert_eq!(
        (gate.used("ws_1"), gate.storage_used("ws_1")),
        (0, 0),
        "never below zero"
    );
    // Another workspace is not touched.
    gate.release("ws_2", 1, 1);
    assert_eq!(gate.used("ws_2"), 0);
}

#[test]
fn a_release_before_the_workspace_was_read_from_the_store_is_left_alone() {
    // The store no longer holds the file, so the first read will not count it: taking it back now would count twice.
    let mut gate = Gate::new().usage(|_| Some((5, 500)));
    gate.release("ws_1", 3, 300);
    assert_eq!(gate.storage_of("ws_1"), 500);
}

fn op(n: u32) -> NewOp {
    NewOp {
        actor: "agent:a".into(),
        key: format!("k{n}"),
        command: Command::RemoveNode {
            id: format!("n{n}"),
        },
    }
}

#[test]
fn a_memory_store_stamps_its_rooms_and_forgets_a_removed_one() {
    static NOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1_000);
    fn clock() -> u64 {
        NOW.load(std::sync::atomic::Ordering::SeqCst)
    }
    let mut store = MemoryStore::with_clock(clock);
    let told: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = told.clone();
    store.on_remove(Box::new(move |room| {
        sink.lock().unwrap().push(room.to_owned())
    }));
    assert!(store.ensure_room("a", 1_000));
    assert!(!store.ensure_room("a", 1_000));
    assert_eq!(
        store
            .room_meta("a")
            .map(|m| (m.seq, m.created_ms, m.updated_ms, m.bytes)),
        Some((0, 1_000, 1_000, 0))
    );
    NOW.store(2_000, std::sync::atomic::Ordering::SeqCst);
    store.append("a", op(1)).unwrap();
    store.append("a", op(2)).unwrap();
    store.append("b", op(1)).unwrap();
    let m = store.room_meta("a").unwrap();
    assert_eq!((m.seq, m.created_ms, m.updated_ms), (2, 1_000, 2_000));
    assert!(m.bytes > 0);
    assert_eq!(store.room_metas().count(), 2);
    // A retry of a written key changes neither the size nor the time.
    NOW.store(3_000, std::sync::atomic::Ordering::SeqCst);
    store.append("a", op(2)).unwrap();
    assert_eq!(store.room_meta("a").unwrap(), m);
    let gone = store.remove_room("a").unwrap();
    assert_eq!(gone, m);
    assert!(store.set_room_title("b", Some("Title".into())));
    assert_eq!(
        store.room_meta("b").unwrap().title.as_deref(),
        Some("Title")
    );
    assert!(!store.set_room_title("a", None), "no such room");
    assert_eq!(store.room_meta("a"), None);
    // The head of a name with no room is its floor (ADR-0029): the number the next op of a file made again follows.
    assert_eq!(store.latest_seq("a").unwrap(), 3);
    assert_eq!(store.latest_seq("never-used").unwrap(), 0);
    assert_eq!(
        store.remove_room("a"),
        None,
        "a second remove finds nothing and tells no one"
    );
    assert_eq!(*told.lock().unwrap(), ["a"]);
    // A room made again counts from above the old head (2), one number skipped: 4, not 1 (ADR-0029).
    assert_eq!(store.append("a", op(1)).unwrap().seq, 4);
}

#[test]
fn a_full_workspace_is_a_conflict_with_its_own_code() {
    let r = Refusal::FilesFull { limit: 500 };
    assert_eq!(r.code(), "files_full");
    assert!(r.to_string().contains("500"), "{r}");
}
