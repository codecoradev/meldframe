//! The cases every [`FileIndex`] passes: the in-memory index and the Postgres one run the same functions, each on an empty
//! store. A case panics when an adapter breaks a rule.
//!
//! A [`Harness`] gives a case the index and the one thing an index cannot do itself: write ops to a file the way the
//! server does (the implicit creation of the first op, then the append), so the cases can ask what a written file lists as.

use crate::{Cursor, FileError, FileIndex, MAX_FILES_PER_WORKSPACE, Title, page_limit};
use std::collections::HashSet;

/// The time the cases stamp a file with when they make one, in milliseconds.
pub const AT: u64 = 1_700_000_000_000;

/// What an adapter gives the cases.
pub trait Harness: Sync {
    fn index(&self) -> &dyn FileIndex;
    /// Write `n` ops to the file as the server does: [`FileIndex::admits`] first (its answer is returned, so a full
    /// workspace refuses the first op and nothing is made), then the append of each op, which makes the file.
    fn write(&self, workspace: &str, file: &str, n: usize) -> Result<(), FileError>;
    /// The number of the last op of the file in the log, 0 when there is none: what the log says, apart from the index.
    fn log_seq(&self, workspace: &str, file: &str) -> u64;
    /// The numbers of the ops of the file after `after`, in order, as the log reads them.
    fn seqs_after(&self, workspace: &str, file: &str, after: u64) -> Vec<u64>;
    /// The store's `seq_floor` of the file: the number below which this name has no ops, in its current generation or,
    /// when it has no row, in the next one.
    fn seq_floor(&self, workspace: &str, file: &str) -> u64;
}

pub use crate::contract_floor::{
    a_file_with_no_ops_that_is_deleted_leaves_no_floor,
    a_recreated_empty_file_starts_at_its_floor_and_a_third_generation_climbs,
    a_recreated_file_numbers_its_ops_above_the_old_head,
};

fn title(s: &str) -> Title {
    Title::parse(s).unwrap()
}

fn ids(h: &dyn Harness, ws: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut after: Option<Cursor> = None;
    loop {
        let page = h.index().list(ws, 100, after.as_ref()).unwrap();
        out.extend(page.items.into_iter().map(|e| e.id));
        match page.next {
            Some(c) => after = Some(c),
            None => return out,
        }
    }
}

pub fn an_empty_workspace_lists_nothing(h: &dyn Harness) {
    let page = h.index().list("ws", 50, None).unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.next, None);
    assert_eq!(h.index().get("ws", "f").unwrap(), None);
}

pub fn a_made_file_is_listed_with_its_title_and_no_ops(h: &dyn Harness) {
    let e = h
        .index()
        .create("ws", "f1", Some(&title("Landing page")), AT)
        .unwrap();
    assert_eq!(e.id, "f1");
    assert_eq!(e.title.as_deref(), Some("Landing page"));
    assert_eq!((e.seq, e.created_ms, e.updated_ms), (0, AT, AT));
    assert_eq!(h.index().get("ws", "f1").unwrap(), Some(e.clone()));
    assert_eq!(h.index().list("ws", 50, None).unwrap().items, [e]);
    let bare = h.index().create("ws", "f2", None, AT + 1).unwrap();
    assert_eq!(bare.title, None);
}

pub fn a_name_that_is_taken_is_refused_whether_it_was_made_or_written(h: &dyn Harness) {
    h.index().create("ws", "made", None, AT).unwrap();
    assert_eq!(
        h.index().create("ws", "made", None, AT).unwrap_err(),
        FileError::Exists
    );
    h.write("ws", "written", 1).unwrap();
    assert_eq!(
        h.index().create("ws", "written", None, AT).unwrap_err(),
        FileError::Exists
    );
    // Another workspace may use either name.
    h.index().create("ws2", "made", None, AT).unwrap();
    h.index().create("ws2", "written", None, AT).unwrap();
}

pub fn a_file_that_exists_only_through_its_ops_is_listed_with_its_last_op(h: &dyn Harness) {
    h.write("ws", "implicit", 3).unwrap();
    let e = h.index().get("ws", "implicit").unwrap().unwrap();
    assert_eq!((e.title.as_deref(), e.seq), (None, 3));
    assert!(e.updated_ms >= e.created_ms, "{e:?}");
    assert_eq!(h.index().list("ws", 50, None).unwrap().items.len(), 1);
    // Writing more moves `seq`, and never the id or the creation time.
    h.write("ws", "implicit", 2).unwrap();
    let later = h.index().get("ws", "implicit").unwrap().unwrap();
    assert_eq!(later.seq, h.log_seq("ws", "implicit"));
    assert!(later.seq > e.seq);
    assert_eq!(later.created_ms, e.created_ms);
}

pub fn admits_answers_for_a_first_op_and_makes_nothing(h: &dyn Harness) {
    h.index().admits("ws", "new").unwrap();
    assert_eq!(
        h.index().get("ws", "new").unwrap(),
        None,
        "a look made no file"
    );
    assert!(h.index().list("ws", 50, None).unwrap().items.is_empty());
    h.index().create("ws", "c", None, AT).unwrap();
    h.index().admits("ws", "c").unwrap();
    h.write("ws", "w", 1).unwrap();
    assert_eq!(ids(h, "ws").len(), 2);
}

pub fn a_file_whose_first_op_was_never_written_is_not_listed(h: &dyn Harness) {
    // The server asks `admits`, and the file is made by the first op that is accepted: a first op that is refused
    // (a bad command, a conflict, a missing dependency) never reaches the store, so no empty file takes a place.
    h.index().admits("ws", "refused").unwrap();
    assert_eq!(ids(h, "ws"), Vec::<String>::new());
    h.write("ws", "kept", 1).unwrap();
    assert_eq!(ids(h, "ws"), ["kept"]);
}

pub fn rename_sets_and_clears_a_title_and_moves_nothing_else(h: &dyn Harness) {
    h.write("ws", "f", 2).unwrap();
    let before = h.index().get("ws", "f").unwrap().unwrap();
    let named = h
        .index()
        .rename("ws", "f", Some(&title("Pricing")))
        .unwrap();
    assert_eq!(named.title.as_deref(), Some("Pricing"));
    assert_eq!(
        (
            named.id.as_str(),
            named.seq,
            named.created_ms,
            named.updated_ms
        ),
        ("f", before.seq, before.created_ms, before.updated_ms)
    );
    let again = h
        .index()
        .rename("ws", "f", Some(&title("Pricing v2")))
        .unwrap();
    assert_eq!(again.title.as_deref(), Some("Pricing v2"));
    let cleared = h.index().rename("ws", "f", None).unwrap();
    assert_eq!(cleared.title, None);
    assert_eq!(
        h.index().rename("ws", "missing", None).unwrap_err(),
        FileError::NotFound
    );
    // The same title on two files is fine: a title is a label, not a name.
    h.index()
        .create("ws", "g", Some(&title("Pricing")), AT)
        .unwrap();
    h.index()
        .rename("ws", "f", Some(&title("Pricing")))
        .unwrap();
}

pub fn delete_removes_the_file_and_says_what_it_freed(h: &dyn Harness) {
    h.write("ws", "f", 4).unwrap();
    h.index().create("ws", "keep", None, AT).unwrap();
    let gone = h.index().delete("ws", "f").unwrap();
    assert_eq!(gone.ops, 4);
    assert!(gone.bytes > 0, "the ops had a size: {gone:?}");
    assert_eq!(h.index().get("ws", "f").unwrap(), None);
    assert!(
        h.seqs_after("ws", "f", 0).is_empty(),
        "the log went with it"
    );
    assert_eq!(
        h.log_seq("ws", "f"),
        5,
        "what is left is its floor (ADR-0029)"
    );
    assert_eq!(ids(h, "ws"), ["keep"]);
    assert_eq!(
        h.index().delete("ws", "f").unwrap_err(),
        FileError::NotFound
    );
    // A file with no ops frees nothing, and the name is free again.
    let none = h.index().delete("ws", "keep").unwrap();
    assert_eq!((none.ops, none.bytes), (0, 0));
    h.index().create("ws", "f", None, AT).unwrap();
}

pub fn a_workspace_never_reaches_another_workspaces_files(h: &dyn Harness) {
    h.write("ws", "f", 1).unwrap();
    h.index()
        .create("ws2", "g", Some(&title("Theirs")), AT)
        .unwrap();
    assert_eq!(ids(h, "ws"), ["f"]);
    assert_eq!(ids(h, "ws2"), ["g"]);
    assert_eq!(h.index().get("ws", "g").unwrap(), None);
    assert_eq!(
        h.index().rename("ws", "g", None).unwrap_err(),
        FileError::NotFound
    );
    assert_eq!(
        h.index().delete("ws", "g").unwrap_err(),
        FileError::NotFound
    );
    assert!(h.index().get("ws2", "g").unwrap().is_some(), "still there");
    // The key is not the two names glued together: workspace "a/b" file "c" is not workspace "a" file "b/c".
    h.index().create("a/b", "c", None, AT).unwrap();
    assert_eq!(h.index().get("a", "b/c").unwrap(), None);
    assert_eq!(
        h.index().delete("a", "b/c").unwrap_err(),
        FileError::NotFound
    );
}

pub fn a_page_is_newest_first_and_the_cursor_walks_it_whole(h: &dyn Harness) {
    for i in 0..8u64 {
        h.index()
            .create("ws", &format!("f{i}"), None, AT + i)
            .unwrap();
    }
    let first = h.index().list("ws", 3, None).unwrap();
    let names: Vec<_> = first.items.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(names, ["f7", "f6", "f5"]);
    let second = h.index().list("ws", 3, first.next.as_ref()).unwrap();
    assert_eq!(second.items.len(), 3);
    assert_eq!(second.items[0].id, "f4");
    let third = h.index().list("ws", 3, second.next.as_ref()).unwrap();
    assert_eq!(
        third
            .items
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        ["f1", "f0"]
    );
    assert_eq!(third.next, None, "the last page has no cursor");
    // An exact multiple ends with no cursor too, or with one whose page is empty.
    let all = h.index().list("ws", 8, None).unwrap();
    assert_eq!(all.items.len(), 8);
    assert!(
        all.next.is_none()
            || h.index()
                .list("ws", 8, all.next.as_ref())
                .unwrap()
                .items
                .is_empty()
    );
}

pub fn a_listing_in_progress_loses_and_repeats_nothing_when_files_come_and_go(h: &dyn Harness) {
    for i in 0..9u64 {
        h.index()
            .create("ws", &format!("a{i}"), None, AT + i)
            .unwrap();
    }
    let page1 = h.index().list("ws", 4, None).unwrap();
    let mut seen: Vec<String> = page1.items.iter().map(|e| e.id.clone()).collect();
    // Files made after the first page sort before the cursor and are not in the rest; one deleted that was on the
    // first page and one not yet read change nothing else.
    for i in 0..3u64 {
        h.index()
            .create("ws", &format!("late{i}"), None, AT + 100 + i)
            .unwrap();
    }
    h.index().delete("ws", &seen[0]).unwrap();
    h.index().delete("ws", "a1").unwrap();
    let mut after = page1.next;
    while let Some(c) = after {
        let p = h.index().list("ws", 4, Some(&c)).unwrap();
        seen.extend(p.items.iter().map(|e| e.id.clone()));
        after = p.next;
    }
    let unique: HashSet<_> = seen.iter().collect();
    assert_eq!(unique.len(), seen.len(), "no file twice: {seen:?}");
    for i in [0u64, 2, 3, 4, 5, 6, 7, 8] {
        assert!(seen.contains(&format!("a{i}")), "a{i} was lost: {seen:?}");
    }
    assert!(
        !seen.iter().any(|s| s.starts_with("late")),
        "a later file is not in an earlier listing"
    );
}

pub fn the_size_of_a_page_is_held_to_its_bounds(h: &dyn Harness) {
    for i in 0..3 {
        h.index()
            .create("ws", &format!("f{i}"), None, AT + i)
            .unwrap();
    }
    assert_eq!(page_limit(None), 50);
    assert_eq!(page_limit(Some(0)), 1);
    assert_eq!(page_limit(Some(10_000)), 100);
    assert_eq!(
        h.index()
            .list("ws", page_limit(Some(0)), None)
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(
        h.index()
            .list("ws", page_limit(Some(10_000)), None)
            .unwrap()
            .items
            .len(),
        3
    );
}

pub fn a_workspace_holds_at_most_the_limit_and_a_delete_frees_a_place(h: &dyn Harness) {
    for i in 0..MAX_FILES_PER_WORKSPACE {
        h.index().create("ws", &format!("f{i}"), None, AT).unwrap();
    }
    assert_eq!(
        h.index().create("ws", "over", None, AT).unwrap_err(),
        FileError::Full
    );
    assert_eq!(h.index().admits("ws", "over").unwrap_err(), FileError::Full);
    assert_eq!(h.write("ws", "over", 1).unwrap_err(), FileError::Full);
    assert_eq!(
        h.index().get("ws", "over").unwrap(),
        None,
        "a refusal left nothing"
    );
    // A file that is there needs no place, a rename needs none, and another workspace has its own count.
    h.index().admits("ws", "f0").unwrap();
    h.index().rename("ws", "f0", None).unwrap();
    h.write("ws", "f1", 1).unwrap();
    h.index().create("ws2", "x", None, AT).unwrap();
    h.index().delete("ws", "f3").unwrap();
    h.index().create("ws", "over", None, AT).unwrap();
    assert_eq!(
        h.index().create("ws", "again", None, AT).unwrap_err(),
        FileError::Full
    );
}

pub fn two_creates_at_once_cannot_both_take_the_last_place(h: &dyn Harness) {
    for i in 0..MAX_FILES_PER_WORKSPACE - 1 {
        h.index().create("ws", &format!("f{i}"), None, AT).unwrap();
    }
    // Creates race for the store's own lock. The first op of a new name asks `admits` and writes under the server's lock, so
    // a write is never concurrent with another write or a create of the same process.
    let results: Vec<Result<(), FileError>> = std::thread::scope(|s| {
        let tasks: Vec<_> = (0..6)
            .map(|t| {
                s.spawn(move || {
                    h.index()
                        .create("ws", &format!("race{t}"), None, AT)
                        .map(|_| ())
                })
            })
            .collect();
        tasks.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let made = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(made, 1, "one place, one winner: {results:?}");
    assert!(
        results
            .iter()
            .filter(|r| r.is_err())
            .all(|r| *r == Err(FileError::Full))
    );
    assert_eq!(ids(h, "ws").len(), MAX_FILES_PER_WORKSPACE);
}

pub fn the_same_name_made_at_once_is_made_once(h: &dyn Harness) {
    let results: Vec<Result<(), FileError>> = std::thread::scope(|s| {
        let tasks: Vec<_> = (0..6)
            .map(|_| s.spawn(|| h.index().create("ws", "same", None, AT).map(|_| ())))
            .collect();
        tasks.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "{results:?}"
    );
    assert!(
        results
            .iter()
            .filter(|r| r.is_err())
            .all(|r| *r == Err(FileError::Exists))
    );
}

pub fn a_delete_and_a_write_at_once_leave_a_whole_file_or_none(h: &dyn Harness) {
    h.write("ws", "f", 2).unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            let _ = h.index().delete("ws", "f");
        });
        s.spawn(|| {
            let _ = h.write("ws", "f", 1);
        });
    });
    match h.index().get("ws", "f").unwrap() {
        Some(e) => assert_eq!(e.seq, h.log_seq("ws", "f"), "the row and the log agree"),
        None => assert!(h.seqs_after("ws", "f", 0).is_empty(), "no row means no log"),
    }
}

pub fn a_title_is_refused_not_cleaned(_: &dyn Harness) {
    for bad in [
        "",
        "   ",
        "a\nb",
        "a\u{0}b",
        "a\u{202e}b",
        "a\u{200b}b",
        &"x".repeat(129),
    ] {
        assert!(
            matches!(Title::parse(bad), Err(FileError::Invalid(_))),
            "{bad:?}"
        );
    }
    assert!(Title::parse(&"x".repeat(128)).is_ok());
    assert!(Title::parse("Prix \u{e9}t\u{e9} \u{1f600}").is_ok());
    assert_eq!(
        Title::parse(" padded ").unwrap().as_str(),
        " padded ",
        "kept as written"
    );
    for bad in [
        "",
        "x",
        "1",
        "1:",
        ":a",
        "01:a",
        "-1:a",
        "99999999999999999:a",
    ] {
        let r = Cursor::parse(bad);
        assert!(r.is_err(), "{bad:?} -> {r:?}");
    }
    let c = Cursor {
        created_ms: AT,
        id: "f1".into(),
    };
    assert_eq!(Cursor::parse(&c.encode()).unwrap(), c);
}

/// Run every case of this module as a test of its own, on the harness `$make` builds for each (an expression that
/// gives a value implementing [`Harness`]; an adapter whose database is not there returns early before the macro runs it).
#[macro_export]
macro_rules! files_contract {
    ($make:expr) => {
        $crate::files_contract!(@each $make;
            an_empty_workspace_lists_nothing,
            a_made_file_is_listed_with_its_title_and_no_ops,
            a_name_that_is_taken_is_refused_whether_it_was_made_or_written,
            a_file_that_exists_only_through_its_ops_is_listed_with_its_last_op,
            admits_answers_for_a_first_op_and_makes_nothing,
            a_file_whose_first_op_was_never_written_is_not_listed,
            a_recreated_file_numbers_its_ops_above_the_old_head,
            a_recreated_empty_file_starts_at_its_floor_and_a_third_generation_climbs,
            a_file_with_no_ops_that_is_deleted_leaves_no_floor,
            rename_sets_and_clears_a_title_and_moves_nothing_else,
            delete_removes_the_file_and_says_what_it_freed,
            a_workspace_never_reaches_another_workspaces_files,
            a_page_is_newest_first_and_the_cursor_walks_it_whole,
            a_listing_in_progress_loses_and_repeats_nothing_when_files_come_and_go,
            the_size_of_a_page_is_held_to_its_bounds,
            a_workspace_holds_at_most_the_limit_and_a_delete_frees_a_place,
            two_creates_at_once_cannot_both_take_the_last_place,
            the_same_name_made_at_once_is_made_once,
            a_delete_and_a_write_at_once_leave_a_whole_file_or_none,
            a_title_is_refused_not_cleaned,
        );
    };
    (@each $make:expr; $($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            let Some(h) = $make else { return };
            $crate::contract::$name(&h);
        }
    )*};
}
