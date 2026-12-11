//! A file deleted and made again under the same name counts from above its old head (ADR-0029): a replica that followed the
//! old file starts again as the new, empty one at that number, and keeps nothing of what it held.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

#[path = "sync_common/mod.rs"]
mod common;

use common::{add, base, upd};
use meldframe_history::sync::{EventOutcome, Replica, ReplicaError, ResyncError};

const ACTOR: &str = "user:a";

#[test]
fn a_replica_started_again_is_the_empty_file_at_the_number_and_holds_nothing_of_the_old_one() {
    let mut r = Replica::new(ACTOR, "s1", base(), 3).unwrap();
    r.apply(&upd("a", |p| p.x = Some(5.0))).unwrap();
    r.apply(&upd("a", |p| p.y = Some(7.0))).unwrap();
    assert_eq!(r.pending_len(), 2);
    assert!(r.can_undo());
    assert_eq!(r.restart(4).unwrap(), 2, "both pending ops are dropped");
    assert_eq!(r.seq(), 4);
    assert!(r.nodes().is_empty() && r.base().is_empty());
    assert_eq!(r.pending_len(), 0);
    assert!(r.unconfirmed().is_empty() && r.take_outbox().is_empty());
    assert!(
        !r.can_undo() && !r.can_redo(),
        "the undo history starts empty"
    );
    r.check_consistency().unwrap();
}

#[test]
fn the_new_files_ops_continue_the_number_and_a_skipped_one_is_a_gap() {
    let mut r = Replica::new(ACTOR, "s1", base(), 3).unwrap();
    r.restart(4).unwrap();
    // The first op of the new file is the floor plus one.
    let first = r.on_event(5, "user:b", &add("n1", "frame", None)).unwrap();
    assert!(matches!(
        first,
        EventOutcome::Confirmed | EventOutcome::Rebased { .. }
    ));
    assert_eq!(r.seq(), 5);
    assert_eq!(r.nodes().len(), 1);
    // The old file's next number is not the new file's.
    let skipped = r.on_event(7, "user:b", &add("n2", "frame", None));
    assert!(
        matches!(skipped, Err(ReplicaError::Gap { .. })),
        "{skipped:?}"
    );
}

#[test]
fn a_number_below_the_one_already_applied_is_refused_and_leaves_the_replica_as_it_was() {
    let mut r = Replica::new(ACTOR, "s1", base(), 3).unwrap();
    r.apply(&upd("a", |p| p.x = Some(5.0))).unwrap();
    let err = r.restart(2).unwrap_err();
    assert_eq!(err, ResyncError::Behind { have: 3, got: 2 });
    assert_eq!((r.seq(), r.pending_len(), r.nodes().len()), (3, 1, 4));
    assert!(r.can_undo());
}

#[test]
fn started_again_at_its_own_number_it_still_drops_what_it_held() {
    let mut r = Replica::new(ACTOR, "s1", base(), 3).unwrap();
    r.apply(&upd("a", |p| p.x = Some(5.0))).unwrap();
    assert_eq!(r.restart(3).unwrap(), 1);
    assert_eq!((r.seq(), r.nodes().len(), r.pending_len()), (3, 0, 0));
}
