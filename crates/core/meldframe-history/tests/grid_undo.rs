//! E3.6 slice 1: undo and redo of the grid fields. `columns` and `rows` are replaced as a whole list and `cell` has three
//! states; each goes back exactly, and a remote edit of the same field drops it from my step (`docs/grid-layout.md` 4.4).

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::{base, snap, upd};
use meldframe_protocol::{Cell, Track, TrackKind};

fn fixed(size: f64) -> Track {
    Track {
        kind: TrackKind::Fixed,
        size: Some(size),
    }
}

fn fill() -> Track {
    Track {
        kind: TrackKind::Fill,
        size: None,
    }
}

fn at(col: u32, row: u32) -> Cell {
    Cell {
        col: Some(col),
        row: Some(row),
        col_span: 1,
        row_span: 1,
    }
}

#[test]
fn undo_of_setting_columns_and_rows_empties_the_lists_and_redo_sets_them() {
    let mut s = base();
    let before = snap(&s);
    s.apply(&upd("a", |p| {
        p.columns = Some(vec![fixed(120.0), fill()]);
        p.rows = Some(vec![fill()]);
    }))
    .unwrap();
    assert_eq!(s.node("a").unwrap().columns.len(), 2);
    assert!(s.undo().is_some());
    assert!(s.node("a").unwrap().columns.is_empty() && s.node("a").unwrap().rows.is_empty());
    assert_eq!(snap(&s), before);
    assert!(s.redo().is_some());
    assert_eq!(s.node("a").unwrap().columns, vec![fixed(120.0), fill()]);
    assert_eq!(s.node("a").unwrap().rows, vec![fill()]);
}

#[test]
fn undo_of_replacing_or_clearing_a_list_restores_the_old_whole_list() {
    let mut s = base();
    s.apply(&upd("a", |p| p.columns = Some(vec![fixed(10.0), fill()])))
        .unwrap();
    s.apply(&upd("a", |p| p.columns = Some(vec![fill()])))
        .unwrap();
    s.apply(&upd("a", |p| p.columns = Some(vec![]))).unwrap();
    assert!(s.node("a").unwrap().columns.is_empty());
    s.undo().unwrap();
    assert_eq!(s.node("a").unwrap().columns, vec![fill()]);
    s.undo().unwrap();
    assert_eq!(s.node("a").unwrap().columns, vec![fixed(10.0), fill()]);
}

#[test]
fn undo_of_setting_replacing_and_removing_a_cell_goes_back_exactly() {
    let mut s = base();
    let before = snap(&s);
    s.apply(&upd("k", |p| p.cell = Some(Some(at(2, 1)))))
        .unwrap();
    s.apply(&upd("k", |p| p.cell = Some(Some(at(3, 4)))))
        .unwrap();
    s.apply(&upd("k", |p| p.cell = Some(None))).unwrap();
    assert!(s.node("k").unwrap().cell.is_none());
    s.undo().unwrap();
    assert_eq!(s.node("k").unwrap().cell, Some(at(3, 4)));
    s.undo().unwrap();
    assert_eq!(s.node("k").unwrap().cell, Some(at(2, 1)));
    s.undo().unwrap();
    assert!(s.node("k").unwrap().cell.is_none());
    assert_eq!(snap(&s), before);
    s.redo().unwrap();
    assert_eq!(s.node("k").unwrap().cell, Some(at(2, 1)));
}

#[test]
fn a_remote_edit_of_another_field_keeps_my_undo_of_the_columns_and_the_cell() {
    let mut s = base();
    s.apply(&upd("a", |p| p.columns = Some(vec![fill(), fill()])))
        .unwrap();
    s.apply(&upd("k", |p| p.cell = Some(Some(at(1, 1)))))
        .unwrap();
    s.apply_remote(&upd("a", |p| p.x = Some(12.0))).unwrap();
    s.apply_remote(&upd("k", |p| p.y = Some(3.0))).unwrap();
    s.undo().unwrap();
    assert!(s.node("k").unwrap().cell.is_none());
    assert_eq!(s.node("k").unwrap().y, 3.0, "the other actor's field stays");
    s.undo().unwrap();
    assert!(s.node("a").unwrap().columns.is_empty());
    assert_eq!(s.node("a").unwrap().x, 12.0);
    s.redo().unwrap();
    assert_eq!(s.node("a").unwrap().columns.len(), 2);
}

#[test]
fn a_remote_write_of_the_same_list_or_cell_drops_it_from_my_step() {
    let mut s = base();
    let built = s.undo_depth();
    s.apply(&upd("a", |p| p.columns = Some(vec![fill(), fill()])))
        .unwrap();
    s.apply(&upd("k", |p| p.cell = Some(Some(at(1, 1)))))
        .unwrap();
    assert_eq!(s.undo_depth(), built + 2);
    // The other actor writes the same two fields after me: my undo must not overwrite them, so nothing is left of
    // either step (a step with no field left goes).
    s.apply_remote(&upd("a", |p| p.columns = Some(vec![fixed(50.0)])))
        .unwrap();
    s.apply_remote(&upd("k", |p| p.cell = Some(Some(at(2, 2)))))
        .unwrap();
    assert_eq!(s.undo_depth(), built, "both steps went");
    assert_eq!(s.node("a").unwrap().columns, vec![fixed(50.0)]);
    assert_eq!(s.node("k").unwrap().cell, Some(at(2, 2)));
}
