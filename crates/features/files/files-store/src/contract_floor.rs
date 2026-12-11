//! The cases of the contract about a file that is deleted and made again (ADR-0029): its numbers continue above the old head, an
//! empty file made again starts at its floor, and a file that never had an op leaves no floor. They are part of
//! [`crate::contract`] (which re-exports them) and run with the rest by [`crate::files_contract`].

use crate::contract::{AT, Harness};

pub fn a_recreated_file_numbers_its_ops_above_the_old_head(h: &dyn Harness) {
    assert_eq!(h.seq_floor("ws", "f"), 0, "a name that never was");
    h.write("ws", "f", 5).unwrap();
    assert_eq!(h.seq_floor("ws", "f"), 0, "a file that was never deleted");
    assert_eq!(h.seqs_after("ws", "f", 0), [1, 2, 3, 4, 5]);
    h.index().delete("ws", "f").unwrap();
    // Without a row the next generation's floor is already known: one above the old head, so the old head itself is
    // not a number the new file can be mistaken for.
    assert_eq!(h.seq_floor("ws", "f"), 6);
    assert_eq!(
        h.log_seq("ws", "f"),
        6,
        "a name with no file is at its floor, the number the next op follows"
    );
    h.write("ws", "f", 2).unwrap();
    assert_eq!(h.seq_floor("ws", "f"), 6);
    assert_eq!(
        h.seqs_after("ws", "f", 0),
        [7, 8],
        "the log of this file only"
    );
    assert_eq!(h.seqs_after("ws", "f", 5), [7, 8]);
    assert_eq!(h.seqs_after("ws", "f", 7), [8]);
    assert_eq!(h.log_seq("ws", "f"), 8);
    assert_eq!(h.index().get("ws", "f").unwrap().unwrap().seq, 8);
    // Another workspace's file of the same name has its own numbers.
    h.write("ws2", "f", 1).unwrap();
    assert_eq!(h.seqs_after("ws2", "f", 0), [1]);
    assert_eq!(h.seq_floor("ws2", "f"), 0);
}

pub fn a_recreated_empty_file_starts_at_its_floor_and_a_third_generation_climbs(h: &dyn Harness) {
    h.write("ws", "f", 3).unwrap();
    h.index().delete("ws", "f").unwrap();
    let made = h.index().create("ws", "f", None, AT).unwrap();
    assert_eq!(made.seq, 4, "no ops yet: the head is the floor");
    assert_eq!(h.log_seq("ws", "f"), 4);
    assert_eq!(h.seq_floor("ws", "f"), 4);
    assert_eq!(h.seqs_after("ws", "f", 0), Vec::<u64>::new());
    h.write("ws", "f", 1).unwrap();
    assert_eq!(h.seqs_after("ws", "f", 0), [5]);
    h.index().delete("ws", "f").unwrap();
    assert_eq!(
        h.seq_floor("ws", "f"),
        6,
        "never lower than the last head plus one"
    );
    h.write("ws", "f", 1).unwrap();
    assert_eq!(h.seqs_after("ws", "f", 0), [7]);
}

pub fn a_file_with_no_ops_that_is_deleted_leaves_no_floor(h: &dyn Harness) {
    h.index().create("ws", "empty", None, AT).unwrap();
    h.index().delete("ws", "empty").unwrap();
    assert_eq!(h.seq_floor("ws", "empty"), 0);
    assert_eq!(h.log_seq("ws", "empty"), 0);
    h.write("ws", "empty", 1).unwrap();
    assert_eq!(
        h.seqs_after("ws", "empty", 0),
        [1],
        "nothing was ever replayable from it"
    );
}
