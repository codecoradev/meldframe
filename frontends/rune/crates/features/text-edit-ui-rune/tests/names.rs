//! The names, roles and focus of the field (E8.3.8), read from the tree and the accessibility tree the headless runtime gives.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

fn open_window() -> Rt {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    rt
}

#[test]
fn the_field_is_one_text_box_with_the_name_the_crate_gives_it() {
    let rt = open_window();
    let tree = rt.accessibility_json().to_string();
    assert!(
        tree.contains(&format!("\"name\":\"{}\"", text_edit_ui_rune::NAME)),
        "no text box named {} in {tree}",
        text_edit_ui_rune::NAME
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

#[test]
fn a_hostile_name_and_nothing_else_of_the_node_is_in_the_window_but_the_text_being_edited() {
    // The field's name is the crate's own words; the node's name (a text from the file, made safe by the app layer where it is shown)
    // is not drawn here, so a name with a bidirectional override reaches no label of the window.
    let mut nodes = nodes();
    nodes[1].name = "NodeName\u{202e}x\u{200b}".into();
    let mut rt = window_on(Theme::Dark, nodes);
    begin(&mut rt, "t1");
    let all = json!({"elements": rt.elements().into_iter().map(|e| json!([e.label, e.description, e.text])).collect::<Vec<_>>(), "a11y": rt.accessibility_json()}).to_string();
    assert!(
        !all.contains("NodeName"),
        "the node's name is not in the window: {all}"
    );
    assert!(!all.contains('\u{202e}') && !all.contains('\u{200b}'));
}
