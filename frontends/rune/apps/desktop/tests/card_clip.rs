//! No control of a card sticks out of it (E8.3.12, found by `parity_border.rs`: the Remove border button started 8 points before the right
//! card's edge, so the card clipped it and a press on its middle met nothing). The window is tall, so the card does not scroll, and every
//! element a person can focus or press under the right card has its whole box inside the card, on both tabs and for each kind of node
//! with its sections drawn at full length (a border and a position control, two shadows, a gradient with its stops, a layout frame, a
//! text). Headless on Linux, the real app layer.

use meldframe_app::RightTab;
use meldframe_protocol::Node;
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::design::*;

fn file() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "rich", "type": "rect", "name": "Rich", "parentId": "root", "x": 10, "y": 20, "w": 100, "h": 50,
         "fill": "#cccccc",
         "border": {"width": 2, "color": "#3366cc", "position": "center"},
         "shadows": [{"x": 1, "y": 2, "blur": 3, "spread": 0, "color": "#00000040"},
                     {"x": 0, "y": 4, "blur": 8, "spread": 1, "color": "#00000020"}],
         "gradient": {"kind": "linear", "angle": 90,
                      "stops": [{"pos": 0, "color": "#ff0000"}, {"pos": 0.5, "color": "#00ff00"}, {"pos": 1, "color": "#0000ff"}]}},
        {"id": "row", "type": "frame", "name": "Row", "parentId": "root", "x": 0, "y": 100, "w": 300, "h": 120,
         "layout": "row", "gap": 8, "padding": 4},
        {"id": "kid", "type": "rect", "name": "Kid", "parentId": "row", "w": 40, "h": 40},
        {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 400, "y": 10, "w": 100, "h": 30, "text": "Hi"}
    ]))
    .expect("the nodes parse")
}

/// The keys of the controls that reach past the card, with how far (points), for the window as it is.
fn sticking_out(rt: &Rt) -> Vec<String> {
    let card = must(rt, "right-card");
    rt.elements()
        .into_iter()
        .filter(|e| {
            !e.exiting && !e.inert && e.focusable && e.path.starts_with(&format!("{}/", card.path))
        })
        .filter(|e| {
            e.rect[2] > 0.0
                && (e.rect[0] < card.rect[0] - 0.01
                    || e.rect[0] + e.rect[2] > card.rect[0] + card.rect[2] + 0.01)
        })
        .map(|e| {
            format!(
                "{} {:?} past the card {:?}",
                e.key.as_deref().unwrap_or(&e.path),
                e.rect,
                card.rect
            )
        })
        .collect()
}

#[test]
fn no_control_of_the_design_side_of_the_right_card_sticks_out_of_it() {
    for select in [
        vec!["rich"],
        vec!["row"],
        vec!["kid"],
        vec!["t1"],
        vec!["root"],
    ] {
        let rt = window_with(file(), &select);
        let card = must(&rt, "right-card");
        let focusable = rt
            .elements()
            .into_iter()
            .filter(|e| e.focusable && e.path.starts_with(&format!("{}/", card.path)))
            .count();
        assert!(
            focusable > 10,
            "{select:?}: the card has its controls ({focusable})"
        );
        let out = sticking_out(&rt);
        assert!(out.is_empty(), "{select:?}: {out:#?}");
    }
}

#[test]
fn no_control_of_the_activity_side_of_the_right_card_sticks_out_of_it() {
    let mut rt = window_with(file(), &["rich"]);
    act(
        &mut rt,
        vec![
            batches(vec![header(1, "agent:a", "p", Some("a note"))], 1, true),
            checkpoints(&["one"], true),
        ],
    );
    open_activity(&mut rt);
    assert_eq!(rt.state.app().state().right_tab, RightTab::Activity);
    let out = sticking_out(&rt);
    assert!(out.is_empty(), "{out:#?}");
}
