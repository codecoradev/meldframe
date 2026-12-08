//! The Cell group and the notes of the app layer for a grid, against the real app layer in the headless runtime (E3.6 slice 7, the Rune
//! half): a child of a grid has the group and a frame of a flow has none, each number is one typed action, Clear cell is one undo step,
//! and the notes the app layer words are drawn as the other notes are.

mod common;

use common::gridkit::*;
use common::*;
use meldframe_app::Action;
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::{Value, json};

fn cell_field(part: &str) -> Value {
    json!({"type": "cell", "part": {"type": part}})
}

#[test]
fn a_child_of_a_grid_has_the_cell_group_and_a_frame_of_a_flow_does_not() {
    let mut rt = window(nodes(GRID_FILE), &["kid"], Theme::Dark);
    let s = must(&rt, "section-cell");
    assert_eq!((s.role, s.label.as_deref()), ("group", Some("Cell")));
    assert_eq!(shown(&rt, "cell-col"), "");
    assert_eq!(shown(&rt, "cell-row"), "");
    assert_eq!(shown(&rt, "cell-colspan"), "");
    assert!(
        element(&rt, "prop-cell-clear").is_none(),
        "no cell to clear"
    );
    for (field, label) in [
        ("cell-col", "Cell column"),
        ("cell-row", "Cell row"),
        ("cell-colspan", "Column span"),
        ("cell-rowspan", "Row span"),
    ] {
        assert_eq!(input(&rt, field).label.as_deref(), Some(label));
    }
    // The column of an auto child is one typed action; the app layer pins the row too.
    enter(&mut rt, "cell-col", "3");
    press_key(&mut rt, Key::Enter);
    assert_eq!(sent_json(&rt), [typed("kid", cell_field("col"), "3")]);
    assert_eq!(
        (shown(&rt, "cell-col"), shown(&rt, "cell-row")),
        ("3".into(), "1".into())
    );
    assert_eq!(steps(&rt), 1);
    assert!(element(&rt, "prop-cell-clear").is_some());
    // No section for a frame that is not a grid's child, or for a grid frame itself whose parent is the page.
    assert!(
        element(
            &window(nodes(GRID_FILE), &["flow"], Theme::Dark),
            "section-cell"
        )
        .is_none()
    );
    assert!(
        element(
            &window(nodes(GRID_FILE), &["cards"], Theme::Dark),
            "section-cell"
        )
        .is_none()
    );
}

#[test]
fn the_cell_of_a_placed_child_is_shown_and_each_number_is_one_typed_action() {
    let mut rt = window(nodes(GRID_FILE), &["placed"], Theme::Dark);
    assert_eq!(
        [
            shown(&rt, "cell-col"),
            shown(&rt, "cell-row"),
            shown(&rt, "cell-colspan"),
            shown(&rt, "cell-rowspan"),
        ],
        ["2", "1", "2", "1"]
    );
    for (field, part, text) in [
        ("cell-row", "row", "2"),
        ("cell-colspan", "colSpan", "1"),
        ("cell-rowspan", "rowSpan", "3"),
    ] {
        rt.state.sent.clear();
        enter(&mut rt, field, text);
        press_key(&mut rt, Key::Enter);
        assert_eq!(sent_json(&rt), [typed("placed", cell_field(part), text)]);
    }
    let cell = props(&rt).cell.unwrap();
    assert_eq!(
        (cell.col, cell.row, cell.col_span, cell.row_span),
        (Some(2), Some(2), 1, 3)
    );
    assert_eq!(steps(&rt), 3);
    // A number that is not a whole number from 1 is refused by the app layer and the field says what the cell has.
    rt.state.app.take_events();
    enter(&mut rt, "cell-col", "0");
    press_key(&mut rt, Key::Enter);
    assert_eq!(refusals(&mut rt), ["invalid_value"]);
    assert_eq!(shown(&rt, "cell-col"), "2");
}

#[test]
fn clear_cell_makes_the_child_auto_again_in_one_step_and_the_focus_goes_to_the_column() {
    let mut rt = window(nodes(GRID_FILE), &["placed"], Theme::Dark);
    click(&mut rt, "prop-cell-clear");
    assert_eq!(
        sent_json(&rt),
        [set(
            "placed",
            json!({"property": "setCell", "value": {"col": null, "row": null, "col_span": 1, "row_span": 1}})
        )]
    );
    assert!(props(&rt).cell.is_none());
    assert!(element(&rt, "prop-cell-clear").is_none());
    let focus = focused(&rt).expect("the focus did not fall to the page");
    assert!(
        focus.path.contains("prop-cell-col/"),
        "the focus is at {}",
        focus.path
    );
    assert_eq!(steps(&rt), 1);
    act(&mut rt, Action::Undo {});
    assert_eq!(props(&rt).cell.unwrap().col, Some(2));
}

#[test]
fn the_notes_of_the_app_layer_for_a_grid_are_drawn_as_the_other_notes_are() {
    let notes = |select: &str| -> Vec<String> {
        window(nodes(GRID_FILE), &[select], Theme::Dark)
            .elements()
            .into_iter()
            .filter(|e| e.role == "note")
            .filter_map(|e| e.text)
            .collect()
    };
    assert_eq!(
        notes("stray"),
        ["A cell names a place in a grid frame: this parent has no grid, so the cell is not read."]
    );
    assert_eq!(
        notes("between"),
        ["Between has no meaning in a grid: it counts as start."]
    );
    assert_eq!(
        notes("stretch"),
        [
            // The frame hugs on both axes, so the flow note of a fill child in a hug parent comes first, then the grid's own.
            "Fill width needs a parent with auto layout that does not hug: the export keeps this width.",
            "Fill width spans a hug track: the grid and the export keep this width at its own size.",
        ]
    );
    assert!(notes("cards").is_empty());
}
