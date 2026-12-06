//! The Ellipse tool through the editor root's window (E8.3.12, the Rune counterpart of `packages/web-e2e/scripts/ellipse-e2e.mjs`):
//! the tool bar, the key E, a drag on the canvas that makes one node of type `ellipse` through the pointer machine of the app layer,
//! its selection in the Layers panel, one undo and redo, the fields a Rectangle gets, the default size of a click, and the button from
//! the keyboard. The pill's pixels are `canvas-ui-rune/tests/ellipse.rs`, the palette entry is `overlays.rs`. Headless on Linux, the
//! real app layer; no macOS window, no GPU and no screen reader.
//!
//! Not asked here: the tooltip of the button (the bar's buttons are the kit's text buttons and have none, `toolbar.rs` says so), and
//! an icon on the button (it is a text button).

use meldframe_app::{Action, Tool};
use meldframe_protocol::{Command, NodeKind};
use rune::Key;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

/// A free place of the page frame of `design::file`: nothing else is there, so a press on it is a press on the frame.
const FROM: (f64, f64) = (400.0, 300.0);
const TO: (f64, f64) = (600.0, 420.0);

fn tool(rt: &Rt) -> Tool {
    rt.state.app().state().tool
}

fn nodes_of(rt: &Rt, kind: NodeKind) -> Vec<meldframe_protocol::Node> {
    rt.state
        .app()
        .nodes()
        .iter()
        .filter(|n| n.kind == kind)
        .cloned()
        .collect()
}

#[test]
fn the_tool_bar_lists_select_frame_rectangle_ellipse_text_in_that_order_each_a_named_button_of_24_points()
 {
    let rt = window(&[]);
    let keys = [
        "tool-select",
        "tool-frame",
        "tool-rectangle",
        "tool-ellipse",
        "tool-text",
    ];
    let tree = rt.accessibility_tree();
    let mut last_x = f32::MIN;
    let mut names = Vec::new();
    for key in keys {
        let e = must(&rt, key);
        assert!(
            e.rect[0] > last_x,
            "{key} is to the right of the one before"
        );
        last_x = e.rect[0];
        assert!(
            e.rect[2] >= 24.0 && e.rect[3] >= 24.0,
            "{key}: {:?}",
            e.rect
        );
        assert_eq!(e.role, "button", "{key}");
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some(key))
            .unwrap_or_else(|| panic!("{key} is not in the accessibility tree"));
        names.push(node.label().unwrap_or_default().to_owned());
        assert_eq!(pressed(&rt, key), Some(key == "tool-select"), "{key}");
    }
    assert_eq!(names, ["Select", "Frame", "Rectangle", "Ellipse", "Text"]);
    assert_eq!(
        must(&rt, "tool-ellipse").rect[2..],
        must(&rt, "tool-rectangle").rect[2..],
        "the Ellipse button is as large as its neighbour"
    );
}

#[test]
fn e_chooses_the_tool_and_a_drag_makes_one_ellipse_in_the_frame_selected_and_the_tool_goes_back_to_select()
 {
    let mut rt = window(&[]);
    let before = rt.state.app().nodes().len();
    press(&mut rt, Key::Text("e".into()));
    assert_eq!(tool(&rt), Tool::Ellipse);
    assert_eq!(pressed(&rt, "tool-ellipse"), Some(true));
    assert_eq!(pressed(&rt, "tool-rectangle"), Some(false));
    assert_eq!(pressed(&rt, "tool-select"), Some(false));

    drag(&mut rt, FROM, TO);
    let made = nodes_of(&rt, NodeKind::Ellipse);
    assert_eq!(made.len(), 1, "one ellipse, and the file has one more node");
    assert_eq!(rt.state.app().nodes().len(), before + 1);
    let n = &made[0];
    assert_eq!(n.parent_id.as_deref(), Some("root"), "inside the frame");
    assert_eq!((n.x, n.y, n.w, n.h), (400.0, 300.0, 200.0, 120.0));
    assert_eq!(tool(&rt), Tool::Select, "the tool goes back");
    assert_eq!(pressed(&rt, "tool-ellipse"), Some(false));
    assert_eq!(pressed(&rt, "tool-select"), Some(true));
    assert_eq!(
        rt.state.app().state().selection,
        std::slice::from_ref(&n.id)
    );

    // Exactly one op went to the transport: the node, as a person's drag and not as the keys of a nudge.
    let sent = ops(&rt);
    assert!(
        matches!(sent.as_slice(), [Command::AddNode { node, .. }] if node.kind == NodeKind::Ellipse),
        "{sent:?}"
    );

    // The new ellipse is the selected row of the Layers panel: its fill is the selection's, the row of the frame's is not.
    let row = must(&rt, &format!("layer-{}", n.id));
    assert_ne!(row.fill.hex(), must(&rt, "layer-r1").fill.hex());
    // And the Properties panel is its own.
    assert_eq!(shown(&rt, "prop-w"), "200");
    assert_eq!(shown(&rt, "prop-h"), "120");
}

#[test]
fn one_undo_removes_the_ellipse_and_redo_brings_it_back() {
    let mut rt = window(&[]);
    press(&mut rt, Key::Text("e".into()));
    drag(&mut rt, FROM, TO);
    assert_eq!(nodes_of(&rt, NodeKind::Ellipse).len(), 1);
    undo_key(&mut rt);
    assert!(
        nodes_of(&rt, NodeKind::Ellipse).is_empty(),
        "one undo takes the ellipse out"
    );
    redo_key(&mut rt);
    assert_eq!(nodes_of(&rt, NodeKind::Ellipse).len(), 1, "redo");
    undo_key(&mut rt);
    assert!(
        nodes_of(&rt, NodeKind::Ellipse).is_empty(),
        "and undo again"
    );
}

/// The node the tool bar's button and then a drag make.
fn drawn_with(button: &str, kind: NodeKind) -> serde_json::Value {
    let mut rt = window(&[]);
    let had: Vec<String> = rt
        .state
        .app()
        .nodes()
        .iter()
        .map(|n| n.id.clone())
        .collect();
    click(&mut rt, button);
    drag(&mut rt, (400.0, 100.0), (560.0, 200.0));
    let made: Vec<_> = nodes_of(&rt, kind)
        .into_iter()
        .filter(|n| !had.contains(&n.id))
        .collect();
    assert_eq!(made.len(), 1, "{button} made one {kind:?}");
    shape_of(&made[0])
}

#[test]
fn an_ellipse_has_the_fields_a_rectangle_gets_except_the_type() {
    let mut e = drawn_with("tool-ellipse", NodeKind::Ellipse);
    let mut r = drawn_with("tool-rectangle", NodeKind::Rect);
    assert_eq!(e["type"], "ellipse");
    assert_eq!(r["type"], "rect");
    for v in [&mut e, &mut r] {
        v.as_object_mut().expect("a node").remove("type");
    }
    assert_eq!(e, r);
}

#[test]
fn a_click_with_no_drag_makes_an_ellipse_of_the_default_size() {
    let mut rt = window(&[]);
    click(&mut rt, "tool-ellipse");
    assert_eq!(tool(&rt), Tool::Ellipse);
    click_world(&mut rt, FROM);
    let made = nodes_of(&rt, NodeKind::Ellipse);
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].w, made[0].h), (100.0, 100.0));
    undo_key(&mut rt);
    assert!(nodes_of(&rt, NodeKind::Ellipse).is_empty());
}

#[test]
fn the_button_from_the_keyboard_enter_and_space_choose_the_tool_and_tab_reaches_it_between_rectangle_and_text()
 {
    let mut rt = window(&[]);
    // Tab visits the controls in the order of the bar: Rectangle, Ellipse, Text.
    let mut order = Vec::new();
    for _ in 0..60 {
        press(&mut rt, Key::Tab);
        if let Some(k) = focused(&rt) {
            order.push(k);
        }
        if order.last().map(String::as_str) == Some("tool-text") {
            break;
        }
    }
    let tail: Vec<&str> = order
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        ["tool-rectangle", "tool-ellipse", "tool-text"],
        "{order:?}"
    );

    for key in [Key::Enter, Key::Text(" ".into())] {
        // A click gives the button the focus; the tool is put back to Select so that only the key can choose it.
        click(&mut rt, "tool-ellipse");
        act(&mut rt, vec![Action::SetTool { tool: Tool::Select }]);
        assert_eq!(focused(&rt).as_deref(), Some("tool-ellipse"));
        press(&mut rt, key.clone());
        assert_eq!(tool(&rt), Tool::Ellipse, "{key:?} chooses the tool");
    }
}
