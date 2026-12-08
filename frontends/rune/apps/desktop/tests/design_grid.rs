//! The grid parts of the Properties panel in the editor root's right card (E3.6 slice 7, E8.3.4), through Rune's headless runtime and
//! the real app layer: the Grid choice of the Layout direction, the lists of tracks with their Add and Remove, a typed share, and the
//! Cell group of a child of a grid. The panel's own rules (every state, the names, the focus, the limits) are `properties-ui-rune`'s
//! tests; this holds that the shell mounts the grid parts, that a press reaches the app layer as the op the app layer itself makes of
//! the same action, and that no rule of a grid is decided on this side. Headless on Linux: no macOS window, no GPU, no screen reader.

use meldframe_app::{Action, Axis, Property};
use meldframe_desktop::State;
use meldframe_protocol::{LayoutMode, Node, TrackKind};
use rune::Key;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::design::*;

/// The `typed` action of a property field, as the app layer reads it.
fn typed(id: &str, field: Value, text: &str) -> Action {
    serde_json::from_value(
        json!({"type": "typed", "entry": {"type": "property", "id": id, "field": field, "text": text}}),
    )
    .expect("an action")
}

fn set(id: &str, property: Property) -> Action {
    Action::SetProperty {
        id: id.into(),
        property,
    }
}

fn json_of(commands: &[meldframe_protocol::Command]) -> Vec<Value> {
    commands
        .iter()
        .map(|c| serde_json::to_value(c).expect("a command is data"))
        .collect()
}

fn node(state: &State, id: &str) -> Node {
    state
        .app()
        .nodes()
        .iter()
        .find(|n| n.id == id)
        .cloned()
        .expect("the node")
}

#[test]
fn grid_is_chosen_with_the_pointer_and_its_tracks_are_added_typed_and_removed_as_the_app_layer_decides()
 {
    let mut rt = window(&["row"]);
    assert!(
        element(&rt, "grid-columns").is_none(),
        "a row has no list of tracks"
    );
    let before = ops(&rt).len();
    click(&mut rt, "prop-layout-grid");
    assert_eq!(ops(&rt).len(), before + 1, "the choice is one op");
    assert_eq!(node(&rt.state, "row").layout, LayoutMode::Grid);
    let card = must(&rt, "right-card");
    for key in [
        "grid-columns",
        "grid-rows",
        "prop-column-add",
        "prop-row-add",
    ] {
        assert!(
            inside(&must(&rt, key), &card),
            "{key} is drawn inside the card"
        );
    }

    // Two columns are added; each press is the one op the app layer makes of Add, and the list follows the file.
    click(&mut rt, "prop-column-add");
    click(&mut rt, "prop-column-add");
    assert_eq!(node(&rt.state, "row").columns.len(), 2);
    for key in ["prop-column-0", "prop-column-1"] {
        assert!(
            inside(&must(&rt, key), &card),
            "{key} is drawn inside the card"
        );
    }

    // A share typed in the first column is one typed action that the app layer parses: the shell sent the op it makes of the same text.
    let setup = |state: &mut State| {
        state.act(set("row", Property::Layout(LayoutMode::Grid)));
        state.act(set("row", Property::AddTrack { axis: Axis::Width }));
        state.act(set("row", Property::AddTrack { axis: Axis::Width }));
    };
    let mut reference = state(vec!["row".into()]);
    setup(&mut reference);
    let start = ops_of(&reference).len();
    reference.act(typed(
        "row",
        json!({"type": "trackSize", "axis": "width", "index": 0}),
        "3",
    ));
    let want = json_of(&ops_of(&reference)[start..]);
    assert_eq!(want.len(), 1, "the reference is one op");

    let before = ops(&rt).len();
    enter(&mut rt, "prop-column-0-size", "3");
    assert_eq!(ops(&rt).len(), before, "typing sends nothing");
    press(&mut rt, Key::Enter);
    assert_eq!(json_of(&ops(&rt)[before..]), want);
    assert_eq!(node(&rt.state, "row").columns[0].size, Some(3.0));
    assert_eq!(shown(&rt, "prop-column-0-size"), "3");

    // A text the app layer refuses is put back, and sends no op.
    let before = ops(&rt).len();
    enter(&mut rt, "prop-column-0-size", "wide");
    press(&mut rt, Key::Enter);
    assert_eq!(ops(&rt).len(), before);
    assert_eq!(shown(&rt, "prop-column-0-size"), "3");

    // The kind of a track is one `TrackKind` property; a fixed track takes the size the app layer gives it.
    click(&mut rt, "prop-column-1-kind-fixed");
    let columns = node(&rt.state, "row").columns;
    assert_eq!(columns[1].kind, TrackKind::Fixed);
    assert!(columns[1].size.is_some());
    assert_eq!(
        shown(&rt, "prop-column-1-size"),
        columns[1].size.map(|s| s.to_string()).unwrap()
    );

    // Remove takes its own track away and the card keeps its focus rules: the list is one shorter.
    click(&mut rt, "prop-column-1-remove");
    assert_eq!(node(&rt.state, "row").columns.len(), 1);
    assert!(element(&rt, "prop-column-1").is_none());
    assert_eq!(focused(&rt).as_deref(), Some("prop-column-add"));
}

#[test]
fn a_child_of_a_grid_has_its_cell_in_the_card_and_a_typed_number_is_the_op_the_app_layer_makes() {
    let mut rt = window(&["row"]);
    click(&mut rt, "prop-layout-grid");
    act(
        &mut rt,
        vec![Action::Select {
            ids: vec!["kid".into()],
        }],
    );
    let card = must(&rt, "right-card");
    assert!(
        inside(&must(&rt, "section-cell"), &card),
        "the Cell group is in the card for a child of a grid"
    );

    let mut reference = state(vec!["row".into()]);
    reference.act(set("row", Property::Layout(LayoutMode::Grid)));
    reference.act(Action::Select {
        ids: vec!["kid".into()],
    });
    let start = ops_of(&reference).len();
    reference.act(typed(
        "kid",
        json!({"type": "cell", "part": {"type": "col"}}),
        "2",
    ));
    let want = json_of(&ops_of(&reference)[start..]);
    assert_eq!(want.len(), 1, "the reference is one op");

    let before = ops(&rt).len();
    enter(&mut rt, "prop-cell-col", "2");
    press(&mut rt, Key::Enter);
    assert_eq!(json_of(&ops(&rt)[before..]), want);
    let cell = node(&rt.state, "kid").cell.expect("the child has a cell");
    assert_eq!(
        (cell.col, cell.row),
        (Some(2), Some(1)),
        "the app layer pinned the row"
    );
    assert_eq!(shown(&rt, "prop-cell-col"), "2");
    assert_eq!(shown(&rt, "prop-cell-row"), "1");

    // Clear cell is one op and the child is auto again.
    click(&mut rt, "prop-cell-clear");
    assert!(node(&rt.state, "kid").cell.is_none());
    assert!(element(&rt, "prop-cell-clear").is_none());

    // A frame whose parent is not a grid has no Cell group.
    act(
        &mut rt,
        vec![Action::Select {
            ids: vec!["row".into()],
        }],
    );
    assert!(element(&rt, "section-cell").is_none());
}
