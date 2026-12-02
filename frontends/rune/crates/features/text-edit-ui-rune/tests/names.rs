//! The names, roles and focus of the field (E8.3.8), read from the tree and the accessibility tree the headless runtime gives.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;

fn open_window() -> Rt {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    rt
}

#[test]
fn the_field_is_one_text_box_with_the_name_the_crate_gives_it_whatever_the_nodes_name_is() {
    // The node's name comes from the file: a bidirectional override in it reaches no name or label of the window.
    let mut nodes = nodes();
    nodes[1].name = "NodeName\u{202e}x".into();
    let mut rt = window_on(Theme::Dark, nodes);
    begin(&mut rt, "t1");
    let tree = rt.accessibility_json().to_string();
    assert!(
        tree.contains(&format!("\"name\":\"{}\"", text_edit_ui_rune::NAME)),
        "{tree}"
    );
    assert!(
        !tree.contains("NodeName") && !tree.contains('\u{202e}'),
        "{tree}"
    );
}

#[test]
fn the_field_is_the_only_stop_of_the_tab_order_and_it_has_the_focus() {
    let rt = open_window();
    let stops: Vec<_> = rt.elements().into_iter().filter(|e| e.focusable).collect();
    assert_eq!(
        stops.len(),
        1,
        "{:?}",
        stops.iter().map(|e| &e.path).collect::<Vec<_>>()
    );
    assert!(stops[0].focused);
}

#[test]
fn the_element_that_has_the_focus_is_the_one_the_shell_is_told_owns_every_key() {
    let rt = open_window();
    let focused = rt
        .elements()
        .into_iter()
        .find(|e| e.focused)
        .expect("a focus");
    assert_eq!(focused.key.as_deref(), Some(text_edit_ui_rune::INPUT_KEY));
    assert!(rt.state.ui.owns_key(text_edit_ui_rune::INPUT_KEY));
    assert!(!rt.state.ui.owns_key("canvas-host"));
    let closed = window(Theme::Dark);
    assert!(
        !closed.state.ui.owns_key(text_edit_ui_rune::INPUT_KEY),
        "with no edit open nothing is"
    );
}

#[test]
fn the_field_is_at_least_a_hit_area_in_both_directions_whatever_the_node_is() {
    for (w, h) in [(200.0, 24.0), (30.0, 10.0), (1.0, 1.0)] {
        let mut nodes = nodes();
        nodes[1].w = w;
        nodes[1].h = h;
        let mut rt = window_on(Theme::Dark, nodes);
        begin(&mut rt, "t1");
        let r = element(&rt, "text-field").expect("the field").rect;
        assert!(r[2] >= 24.0 && r[3] >= 24.0, "{w}x{h} gave {r:?}");
    }
}
