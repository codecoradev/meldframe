//! The grid fields of the inspector (E3.6 slice 6): the tracks of `columns` and `rows` and the cell of a child,
//! with the same shape as the shadows list (one edit, one undo step; the codes `limit`, `not_found`, `min_tracks`)
//! and the layout notes that say which settings have no effect where the node is.

mod common;
use common::*;
use meldframe_app::{Action, Axis, Event, LayoutNote, Property};
use meldframe_protocol::{Track, TrackKind};

fn set(id: &str, property: Property) -> Action {
    Action::SetProperty {
        id: id.into(),
        property,
    }
}

fn node_json(v: serde_json::Value) -> meldframe_protocol::Node {
    serde_json::from_value(v).unwrap()
}

fn grid_doc() -> Vec<meldframe_protocol::Node> {
    vec![
        node_json(serde_json::json!({
            "id": "g", "type": "frame", "layout": "grid", "w": 300, "h": 200,
            "columns": [{"kind": "fixed", "size": 100}, {"kind": "fill"}]
        })),
        node_json(
            serde_json::json!({"id": "c", "type": "rect", "parentId": "g", "w": 30, "h": 20}),
        ),
    ]
}

fn props(l: &Loopback) -> meldframe_app::Properties {
    l.app.state().properties.clone().unwrap()
}

fn open(l: &mut Loopback, id: &str) {
    l.send(Action::Select { ids: ids(&[id]) });
}

fn track(kind: TrackKind, size: Option<f64>) -> Track {
    Track { kind, size }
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

#[test]
fn a_track_is_set_added_and_removed_as_one_undo_step() {
    let mut l = Loopback::with(grid_doc());
    open(&mut l, "g");
    assert_eq!(props(&l).columns.len(), 2);

    // Replace the fill track with a fixed one, and undo brings the fill back.
    l.send(set(
        "g",
        Property::SetTrack {
            axis: Axis::Width,
            index: 1,
            track: track(TrackKind::Fixed, Some(80.0)),
        },
    ));
    assert_eq!(
        props(&l).columns,
        vec![
            track(TrackKind::Fixed, Some(100.0)),
            track(TrackKind::Fixed, Some(80.0)),
        ]
    );
    l.send(Action::Undo {});
    assert_eq!(props(&l).columns.last().unwrap().kind, TrackKind::Fill);

    // Add appends a fill track; remove takes it away; undo brings it back.
    l.send(set("g", Property::AddTrack { axis: Axis::Width }));
    assert_eq!(props(&l).columns.len(), 3);
    assert_eq!(props(&l).columns.last().unwrap().kind, TrackKind::Fill);
    l.send(set(
        "g",
        Property::RemoveTrack {
            axis: Axis::Width,
            index: 2,
        },
    ));
    assert_eq!(props(&l).columns.len(), 2);
    l.send(Action::Undo {});
    assert_eq!(props(&l).columns.len(), 3);

    // Rows are the other axis: an added row is a fill track.
    l.send(set("g", Property::AddTrack { axis: Axis::Height }));
    assert_eq!(props(&l).rows.len(), 1);
    assert_eq!(props(&l).rows[0].kind, TrackKind::Fill);
}

#[test]
fn a_track_past_its_ends_is_refused_and_the_last_column_stays() {
    let mut l = Loopback::with(grid_doc());
    open(&mut l, "g");
    l.send(set(
        "g",
        Property::SetTrack {
            axis: Axis::Width,
            index: 5,
            track: track(TrackKind::Fixed, Some(10.0)),
        },
    ));
    assert!(
        refused(&mut l).contains(&"not_found".to_string()),
        "{:?}",
        l.events
    );
    // Removing one of two columns works; removing the last one is refused: a grid keeps one.
    l.send(set(
        "g",
        Property::RemoveTrack {
            axis: Axis::Width,
            index: 0,
        },
    ));
    assert!(refused(&mut l).is_empty(), "{:?}", l.events);
    assert_eq!(props(&l).columns.len(), 1);
    l.send(set(
        "g",
        Property::RemoveTrack {
            axis: Axis::Width,
            index: 0,
        },
    ));
    assert!(refused(&mut l).contains(&"min_tracks".to_string()));
    assert_eq!(props(&l).columns.len(), 1);
}

#[test]
fn add_track_stops_at_the_limit() {
    let columns: Vec<serde_json::Value> = (0..24)
        .map(|_| serde_json::json!({"kind": "fill"}))
        .collect();
    let mut l = Loopback::with(vec![node_json(serde_json::json!({
        "id": "g", "type": "frame", "layout": "grid", "w": 300, "h": 200, "columns": columns
    }))]);
    open(&mut l, "g");
    l.send(set("g", Property::AddTrack { axis: Axis::Width }));
    assert!(refused(&mut l).contains(&"limit".to_string()));
    assert_eq!(props(&l).columns.len(), 24);
}

#[test]
fn the_cell_of_a_child_is_set_and_cleared() {
    let mut l = Loopback::with(grid_doc());
    open(&mut l, "c");
    assert!(props(&l).cell.is_none());
    l.send(set(
        "c",
        Property::SetCell {
            col: Some(1),
            row: Some(2),
            col_span: 2,
            row_span: 1,
        },
    ));
    let cell = props(&l).cell.expect("the cell is set");
    assert_eq!(
        (cell.col, cell.row, cell.col_span, cell.row_span),
        (Some(1), Some(2), 2, 1)
    );
    l.send(Action::Undo {});
    assert!(props(&l).cell.is_none());
    // Clearing an explicit cell makes the child auto again (col and row go, the spans come back to one).
    l.send(set(
        "c",
        Property::SetCell {
            col: Some(1),
            row: Some(2),
            col_span: 2,
            row_span: 1,
        },
    ));
    l.send(set(
        "c",
        Property::SetCell {
            col: None,
            row: None,
            col_span: 1,
            row_span: 1,
        },
    ));
    assert!(props(&l).cell.is_none());
}

#[test]
fn a_cell_between_and_a_fill_in_a_hug_track_say_so() {
    let mut l = Loopback::with(vec![
        node_json(serde_json::json!({
            "id": "flow", "type": "frame", "layout": "column", "w": 300, "h": 200
        })),
        node_json(serde_json::json!({
            "id": "cc", "type": "rect", "parentId": "flow", "w": 30, "h": 20,
            "cell": {"col": 1, "row": 1}
        })),
        node_json(serde_json::json!({
            "id": "hg", "type": "frame", "layout": "grid", "sw": "hug", "sh": "hug",
            "w": 100, "h": 100,
            "columns": [{"kind": "fill"}, {"kind": "hug"}], "justify": "between"
        })),
        node_json(serde_json::json!({
            "id": "fc", "type": "rect", "parentId": "hg", "w": 30, "h": 20, "sw": "fill"
        })),
    ]);
    open(&mut l, "cc");
    assert!(
        props(&l).notes.contains(&LayoutNote::CellOnFlowParent {}),
        "a cell on a child of a flow parent has no effect: {:?}",
        props(&l).notes
    );
    open(&mut l, "hg");
    assert!(
        props(&l)
            .notes
            .contains(&LayoutNote::BetweenIgnoredInGrid {}),
        "between has no meaning in a grid: {:?}",
        props(&l).notes
    );
    open(&mut l, "fc");
    assert!(
        props(&l)
            .notes
            .contains(&LayoutNote::FillChildFixedInHugTrack { axis: Axis::Width }),
        "G6 b: the core and the export keep the stored size: {:?}",
        props(&l).notes
    );
}
