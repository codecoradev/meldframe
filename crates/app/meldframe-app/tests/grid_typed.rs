//! The typed fields of the grid inspector (E3.6 slice 7): the size or share of a track, the four numbers of a cell, and the
//! kind of a track. A front end names the field and sends what the person typed (`Action::Typed`) or the kind that was
//! chosen (`Property::TrackKind`); the parse, the range, the default size a kind switch gives and the decision that
//! nothing changes are the app layer's, so no panel parses a number or invents a size.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;
use common::*;
use meldframe_app::{Action, Axis, Event, Property, TextField, TypedText};
use meldframe_app_model::CellPart;
use meldframe_protocol::{Track, TrackKind};

fn node_json(v: serde_json::Value) -> meldframe_protocol::Node {
    serde_json::from_value(v).unwrap()
}

fn file() -> Vec<meldframe_protocol::Node> {
    vec![
        node_json(serde_json::json!({
            "id": "g", "type": "frame", "layout": "grid", "w": 300, "h": 200,
            "columns": [{"kind": "fixed", "size": 100}, {"kind": "fill", "size": 3}, {"kind": "hug"}],
            "rows": [{"kind": "fixed", "size": 40}]
        })),
        node_json(
            serde_json::json!({"id": "c", "type": "rect", "parentId": "g", "w": 30, "h": 20}),
        ),
        node_json(serde_json::json!({
            "id": "p", "type": "rect", "parentId": "g", "w": 30, "h": 20,
            "cell": {"col": 2, "row": 3, "colSpan": 2, "rowSpan": 1}
        })),
        node_json(
            serde_json::json!({"id": "flow", "type": "frame", "layout": "column", "w": 10, "h": 10}),
        ),
    ]
}

fn live(select: &str) -> Loopback {
    let mut l = Loopback::with(file());
    l.send(Action::Select {
        ids: ids(&[select]),
    });
    l.events.clear();
    l
}

fn props(l: &Loopback) -> meldframe_app::Properties {
    l.app.state().properties.clone().unwrap()
}

fn steps(l: &Loopback) -> usize {
    l.app.state().history.undo_steps
}

fn typed(l: &mut Loopback, id: &str, field: TextField, text: &str) -> Vec<String> {
    l.send(Action::Typed {
        entry: TypedText::Property {
            id: id.into(),
            field,
            text: text.into(),
        },
    });
    refused(l)
}

fn set(l: &mut Loopback, id: &str, property: Property) -> Vec<String> {
    l.send(Action::SetProperty {
        id: id.into(),
        property,
    });
    refused(l)
}

fn refused(l: &mut Loopback) -> Vec<String> {
    l.events
        .drain(..)
        .filter_map(|e| match e {
            Event::Refused { code } => Some(code),
            _ => None,
        })
        .collect()
}

fn size(axis: Axis, index: usize) -> TextField {
    TextField::TrackSize { axis, index }
}

fn cell(part: CellPart) -> TextField {
    TextField::Cell { part }
}

fn track(kind: TrackKind, size: Option<f64>) -> Track {
    Track { kind, size }
}

fn kind(axis: Axis, index: usize, kind: TrackKind) -> Property {
    Property::TrackKind { axis, index, kind }
}

fn set_cell(col: Option<u32>, row: Option<u32>, col_span: u32, row_span: u32) -> Property {
    Property::SetCell {
        col,
        row,
        col_span,
        row_span,
    }
}

#[test]
fn a_typed_size_sets_a_fixed_track_and_a_typed_share_sets_a_fill_track() {
    let mut l = live("g");
    assert!(typed(&mut l, "g", size(Axis::Width, 0), " 120 ").is_empty());
    assert_eq!(props(&l).columns[0], track(TrackKind::Fixed, Some(120.0)));
    assert!(typed(&mut l, "g", size(Axis::Width, 1), "5").is_empty());
    assert_eq!(props(&l).columns[1], track(TrackKind::Fill, Some(5.0)));
    assert!(typed(&mut l, "g", size(Axis::Height, 0), "64.5").is_empty());
    assert_eq!(props(&l).rows[0], track(TrackKind::Fixed, Some(64.5)));
    assert_eq!(steps(&l), 3);
    // One undo step each: the row comes back first.
    l.send(Action::Undo {});
    assert_eq!(props(&l).rows[0], track(TrackKind::Fixed, Some(40.0)));
}

#[test]
fn a_size_that_says_what_the_track_has_an_empty_text_and_a_bad_one_change_nothing() {
    let mut l = live("g");
    for t in ["100", "100.0", "  ", ""] {
        assert!(
            typed(&mut l, "g", size(Axis::Width, 0), t).is_empty(),
            "{t:?}"
        );
    }
    // A fill track with no share written has the share 1.
    let mut one = Loopback::with(vec![node_json(serde_json::json!({
        "id": "g", "type": "frame", "layout": "grid", "w": 300, "h": 200,
        "columns": [{"kind": "fill"}]
    }))]);
    one.send(Action::Select { ids: ids(&["g"]) });
    assert!(typed(&mut one, "g", size(Axis::Width, 0), "1").is_empty());
    assert_eq!(steps(&one), 0);
    assert_eq!(steps(&l), 0);
    for t in ["abc", "NaN", "inf", "-1"] {
        assert_eq!(
            typed(&mut l, "g", size(Axis::Width, 0), t),
            ["invalid_value"],
            "{t:?}"
        );
    }
    // A share is 1 or more; the core holds the upper bounds (a share past 100, a size past 100,000).
    for t in ["0", "0.5"] {
        assert_eq!(
            typed(&mut l, "g", size(Axis::Width, 1), t),
            ["invalid_value"],
            "{t:?}"
        );
    }
    assert!(!typed(&mut l, "g", size(Axis::Width, 1), "101").is_empty());
    assert!(!typed(&mut l, "g", size(Axis::Width, 0), "100001").is_empty());
    assert_eq!(props(&l).columns[1], track(TrackKind::Fill, Some(3.0)));
    assert_eq!(props(&l).columns[0], track(TrackKind::Fixed, Some(100.0)));
    assert_eq!(steps(&l), 0);
}

#[test]
fn a_hug_track_takes_no_size_and_a_track_that_is_gone_is_not_found() {
    let mut l = live("g");
    assert_eq!(
        typed(&mut l, "g", size(Axis::Width, 2), "10"),
        ["invalid_value"]
    );
    assert_eq!(
        typed(&mut l, "g", size(Axis::Height, 4), "10"),
        ["part_not_found"]
    );
    assert_eq!(steps(&l), 0);
}

#[test]
fn a_kind_switch_gives_the_track_the_size_its_kind_takes() {
    let mut l = live("g");
    // Fixed to hug: no size. Hug to fixed: the default size. Fixed to fill: no share written (one share).
    assert!(set(&mut l, "g", kind(Axis::Width, 0, TrackKind::Hug)).is_empty());
    assert_eq!(props(&l).columns[0], track(TrackKind::Hug, None));
    assert!(set(&mut l, "g", kind(Axis::Width, 2, TrackKind::Fixed)).is_empty());
    assert_eq!(props(&l).columns[2], track(TrackKind::Fixed, Some(100.0)));
    assert!(set(&mut l, "g", kind(Axis::Width, 2, TrackKind::Fill)).is_empty());
    assert_eq!(props(&l).columns[2], track(TrackKind::Fill, None));
    // A fill share is not carried to a fixed track as pixels.
    assert!(set(&mut l, "g", kind(Axis::Width, 1, TrackKind::Fixed)).is_empty());
    assert_eq!(props(&l).columns[1], track(TrackKind::Fixed, Some(100.0)));
    assert_eq!(steps(&l), 4);
    l.send(Action::Undo {});
    assert_eq!(props(&l).columns[1], track(TrackKind::Fill, Some(3.0)));
}

#[test]
fn a_kind_the_track_has_is_no_change_and_a_bad_target_is_refused() {
    let mut l = live("g");
    for (axis, i, k) in [
        (Axis::Width, 0, TrackKind::Fixed),
        (Axis::Width, 1, TrackKind::Fill),
        (Axis::Width, 2, TrackKind::Hug),
    ] {
        assert!(set(&mut l, "g", kind(axis, i, k)).is_empty());
    }
    assert_eq!(steps(&l), 0);
    assert_eq!(
        set(&mut l, "g", kind(Axis::Height, 3, TrackKind::Hug)),
        ["not_found"]
    );
    l.send(Action::Select {
        ids: ids(&["flow"]),
    });
    assert_eq!(
        set(&mut l, "flow", kind(Axis::Width, 0, TrackKind::Hug)),
        ["invalid"]
    );
}

#[test]
fn a_typed_column_or_row_places_the_child_and_the_other_coordinate_comes_with_it() {
    let mut l = live("c");
    assert!(props(&l).cell.is_none());
    // Typing the column of an auto child pins it at row 1: col and row come together.
    assert!(typed(&mut l, "c", cell(CellPart::Col {}), "3").is_empty());
    let c = props(&l).cell.unwrap();
    assert_eq!(
        (c.col, c.row, c.col_span, c.row_span),
        (Some(3), Some(1), 1, 1)
    );
    assert!(typed(&mut l, "c", cell(CellPart::Row {}), "2").is_empty());
    let c = props(&l).cell.unwrap();
    assert_eq!((c.col, c.row), (Some(3), Some(2)));
    assert_eq!(steps(&l), 2);
    // The same number is no change.
    assert!(typed(&mut l, "c", cell(CellPart::Row {}), "2").is_empty());
    assert_eq!(steps(&l), 2);
    l.send(Action::Undo {});
    l.send(Action::Undo {});
    assert!(props(&l).cell.is_none());
    // The row first: the column is 1.
    assert!(typed(&mut l, "c", cell(CellPart::Row {}), "4").is_empty());
    let c = props(&l).cell.unwrap();
    assert_eq!((c.col, c.row), (Some(1), Some(4)));
}

#[test]
fn a_typed_span_keeps_the_place_and_an_auto_child_can_span() {
    let mut l = live("p");
    assert!(typed(&mut l, "p", cell(CellPart::ColSpan {}), "3").is_empty());
    assert!(typed(&mut l, "p", cell(CellPart::RowSpan {}), "2").is_empty());
    let c = props(&l).cell.unwrap();
    assert_eq!(
        (c.col, c.row, c.col_span, c.row_span),
        (Some(2), Some(3), 3, 2)
    );
    assert_eq!(steps(&l), 2);
    // An auto child spans too: a span with no place is a cell the file holds.
    let mut l = live("c");
    assert!(typed(&mut l, "c", cell(CellPart::ColSpan {}), "2").is_empty());
    let c = props(&l).cell.unwrap();
    assert_eq!((c.col, c.row, c.col_span, c.row_span), (None, None, 2, 1));
    // Back to one and no place is no cell at all.
    assert!(typed(&mut l, "c", cell(CellPart::ColSpan {}), "1").is_empty());
    assert!(props(&l).cell.is_none());
}

#[test]
fn a_cell_number_that_is_not_a_whole_number_from_one_is_refused() {
    let mut l = live("c");
    for part in [
        CellPart::Col {},
        CellPart::Row {},
        CellPart::ColSpan {},
        CellPart::RowSpan {},
    ] {
        for t in ["0", "-1", "1.5", "abc", "NaN"] {
            assert_eq!(
                typed(&mut l, "c", cell(part), t),
                ["invalid_value"],
                "{part:?} {t:?}"
            );
        }
        // The core holds the upper bound, 256.
        assert!(
            !typed(&mut l, "c", cell(part), "257").is_empty(),
            "{part:?}"
        );
    }
    assert!(props(&l).cell.is_none());
    assert_eq!(steps(&l), 0);
}

#[test]
fn a_cell_with_spans_of_one_and_no_place_is_cleared_and_a_span_alone_is_kept() {
    let mut l = live("p");
    assert!(set(&mut l, "p", set_cell(None, None, 1, 1)).is_empty());
    assert!(props(&l).cell.is_none());
    assert!(set(&mut l, "p", set_cell(None, None, 2, 1)).is_empty());
    let c = props(&l).cell.unwrap();
    assert_eq!((c.col, c.row, c.col_span), (None, None, 2));
    // A column with no row is still refused.
    assert_eq!(set(&mut l, "p", set_cell(Some(1), None, 1, 1)), ["invalid"]);
}
