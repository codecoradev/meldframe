//! The rule of `Follow`, which of the rows the list reveals when the selection changes, as a table with no window, and what a poll
//! costs: it runs on every frame, so a selection that did not change must allocate nothing, however many nodes a marquee took.

// A counting allocator, as `canvas-ui-rune/tests/paint.rs` has one (the counter is the thread's).
#![allow(unsafe_code)]

use layers_ui_rune::Follow;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: every call is handed to the system allocator unchanged; the counter is a plain thread local `Cell`.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn a_new_selection_reveals_its_newest_node_once() {
    let mut f = Follow::default();
    assert_eq!(
        f.target(&ids(&[])),
        None,
        "nothing selected, nothing to show"
    );
    assert_eq!(f.target(&ids(&["a"])).as_deref(), Some("layer-a"));
    assert_eq!(
        f.target(&ids(&["a"])),
        None,
        "the same selection is not followed twice"
    );
    // The newest is the last the app layer lists: a node added to the selection, or the last of a marquee.
    assert_eq!(f.target(&ids(&["a", "b"])).as_deref(), Some("layer-b"));
    assert_eq!(f.target(&ids(&["b", "a"])).as_deref(), Some("layer-a"));
}

#[test]
fn clearing_the_selection_reveals_nothing_and_forgets_it() {
    let mut f = Follow::default();
    assert!(f.target(&ids(&["a"])).is_some());
    assert_eq!(f.target(&ids(&[])), None);
    // A person who scrolled away and selects the same node again gets it shown again.
    assert_eq!(f.target(&ids(&["a"])).as_deref(), Some("layer-a"));
}

#[test]
fn an_id_is_made_into_the_key_of_its_row_as_it_is() {
    // The id is the file's own and is never cleaned or cut, so the key is the row's exactly, whatever the id holds.
    let mut f = Follow::default();
    let odd = "x/y z\u{202e}";
    assert_eq!(f.target(&ids(&[odd])), Some(format!("layer-{odd}")));
}

#[test]
fn a_selection_is_the_same_when_its_length_and_newest_node_are() {
    // What the rule reads is the newest node: a node taken from the middle changes the length, the newest changing changes the row.
    let mut f = Follow::default();
    assert!(f.target(&ids(&["a", "b", "c"])).is_some());
    assert_eq!(f.target(&ids(&["a", "c"])).as_deref(), Some("layer-c"));
    assert_eq!(f.target(&ids(&["a", "c"])), None);
    assert_eq!(
        f.target(&ids(&["x", "c"])),
        None,
        "the newest is the same node"
    );
    assert_eq!(f.target(&ids(&["c"])).as_deref(), Some("layer-c"));
}

#[test]
fn a_poll_on_an_unchanged_selection_of_twenty_thousand_nodes_allocates_nothing() {
    let selection: Vec<String> = (0..20_000).map(|i| format!("n{i}")).collect();
    let mut follow = Follow::default();
    // The change itself copies the one id the rule reads, and no more.
    let before = allocations();
    assert_eq!(follow.target(&selection).as_deref(), Some("layer-n19999"));
    assert!(
        allocations() - before <= 4,
        "a change allocated more than its id"
    );
    let before = allocations();
    for _ in 0..1_000 {
        assert_eq!(follow.target(&selection), None);
    }
    assert_eq!(allocations() - before, 0, "a poll allocated");
}
