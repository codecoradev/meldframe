//! How the field draws its text (E8.3.8): the node's own size, weight and line height, times the zoom, so that the text stays where the
//! canvas draws it. The line height is the one the layout core pins and Rune's measurer reports (`meldframe-text-rune`), so a line of
//! the field is as tall as a line that is laid out, at every zoom.

mod common;

use common::*;
use meldframe_app::{Action, CameraOp};
use meldframe_camera::Point;
use meldframe_layout::TextMeasurer;
use meldframe_protocol::Node;
use meldframe_text_rune::RuneMeasurer;
use meldframe_ui_rune::bound::Theme;

/// The size, weight and line height of the text of the field's editor.
fn drawn(rt: &Rt) -> (f32, f32, f32) {
    let input = element(rt, "input").expect("the field's editor");
    let style = input.text_style.expect("the editor has a text style");
    (style.size, style.weight, style.line_height)
}

/// The height the layout core lays one line of this node out at.
fn line_of(node: &Node) -> f32 {
    RuneMeasurer::bundled_fonts_only().measure(node, None).1 as f32
}

/// A bold text of 13, a size at which Rune's own line height (1.25 times the size) is not the pin: 16.25 against 17.
fn bold_nodes() -> Vec<Node> {
    let mut nodes = nodes();
    set_size(&mut nodes[1], 13.0);
    nodes[1].font_weight = 700;
    nodes
}

fn zoom(rt: &mut Rt, factor: f64) {
    act(
        rt,
        Action::Camera {
            op: CameraOp::ZoomAt {
                factor,
                at: Point { x: 0.0, y: 0.0 },
            },
        },
    );
}

#[test]
fn the_text_is_the_nodes_own_size_and_weight_with_the_line_height_the_layout_pins() {
    let nodes = bold_nodes();
    let mut rt = window_on(Theme::Dark, nodes.clone());
    begin(&mut rt, "t1");
    let (size, weight, line) = drawn(&rt);
    assert_eq!((size, weight), (13.0, 700.0));
    assert_eq!(line, line_of(&nodes[1]));
    assert_eq!(line, 17.0, "the pin, not 1.25 times the size");
    assert!(
        line >= 13.0,
        "a line is at least as tall as its text: {line}"
    );
}

#[test]
fn the_zoom_scales_the_size_and_the_line_height_stays_the_pin_of_the_scaled_text() {
    let mut nodes = bold_nodes();
    let mut rt = window_on(Theme::Dark, nodes.clone());
    begin(&mut rt, "t1");
    zoom(&mut rt, 2.0);
    let (size, weight, line) = drawn(&rt);
    assert_eq!((size, weight), (26.0, 700.0));
    // The canvas at zoom 2 lays the text out at twice its size.
    set_size(&mut nodes[1], 26.0);
    assert_eq!(line, line_of(&nodes[1]));
}

#[test]
fn a_host_that_forgot_to_follow_the_app_layer_draws_no_field_for_a_draft_of_another_node() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    assert!(element(&rt, "text-field").is_some());
    // The app layer moves to another node and the host does not call `sync`: the draft is still the first node's.
    rt.update(|s, _| {
        s.app.dispatch(Action::TextEdit {
            op: meldframe_app::TextEditOp::Begin { id: "t2".into() },
        });
    });
    settle(&mut rt);
    assert_eq!(rt.state.ui.id(), Some("t1"));
    assert!(
        element(&rt, "text-field").is_none(),
        "no field rather than one for the wrong draft"
    );
}

#[test]
fn selecting_another_node_while_the_edit_is_open_changes_neither_the_style_nor_the_place_of_the_field()
 {
    let mut nodes = bold_nodes();
    set_size(&mut nodes[2], 30.0);
    nodes[2].font_weight = 300;
    let mut rt = window_on(Theme::Dark, nodes);
    begin(&mut rt, "t1");
    let (before, rect) = (
        drawn(&rt),
        element(&rt, "text-field").expect("the field").rect,
    );
    act(
        &mut rt,
        Action::Select {
            ids: vec!["t2".into()],
        },
    );
    assert!(
        rt.state.app.state().text_edit.is_some(),
        "the edit stays open (`meldframe-app`)"
    );
    assert_eq!(drawn(&rt), before);
    assert_eq!(element(&rt, "text-field").expect("the field").rect, rect);
}
