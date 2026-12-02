//! The editor layout at 1440 by 900 and 1280 by 800, computed from the measures of `DESIGN.md` and read from the element tree
//! (the checks of `packages/web-shell/scripts/layout-e2e.mjs`, in points): where each card, the canvas, the tool bar and the
//! status strip are, that no two of them overlap, how the cards fold, and what a press sends.

mod common;

use common::{SIZES, act, element, option_digit, press, rect, tab, toggled, window};
use meldframe_app::{RightTab, Tool};

/// Two rectangles `[x, y, w, h]` overlap when they share area.
fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn right_of(r: [f32; 4]) -> f32 {
    r[0] + r[2]
}

fn bottom_of(r: [f32; 4]) -> f32 {
    r[1] + r[3]
}

#[test]
fn the_cards_the_canvas_and_the_bar_sit_where_the_design_puts_them() {
    for (w, h) in SIZES {
        let rt = window((w, h));
        let at = format!("{w}x{h}");
        // The Layers card: inset 12 from the top, the bottom and the left edge, 260 wide, header 52.
        let layers = rect(&rt, "layers-card");
        assert_eq!(
            [layers[0], layers[1], layers[2], h - bottom_of(layers)],
            [12.0, 12.0, 260.0, 12.0],
            "{at}: the Layers card"
        );
        assert_eq!(rect(&rt, "layers-header")[3], 52.0, "{at}: header");
        // The hairline is the last point of the header, inside it.
        let line = rect(&rt, "layers-header-line");
        assert_eq!([line[1] + line[3], line[3]], [12.0 + 52.0, 1.0], "{at}");
        // The one right card: inset 12, 288 wide on the Design side.
        let right = rect(&rt, "right-card");
        assert_eq!(
            [
                w - right_of(right),
                right[1],
                right[2],
                h - bottom_of(right)
            ],
            [12.0, 12.0, 288.0, 12.0],
            "{at}: the right card"
        );
        assert_eq!(rect(&rt, "right-header")[3], 52.0, "{at}: header");
        let line = rect(&rt, "right-header-line");
        assert_eq!([line[1] + line[3], line[3]], [12.0 + 52.0, 1.0], "{at}");
        // The canvas keeps the room between them, over the whole height.
        assert_eq!(
            rect(&rt, "canvas-region"),
            [272.0, 0.0, w - 272.0 - 300.0, h],
            "{at}: the canvas"
        );
        // The bar: centred, 20 from the bottom.
        let bar = rect(&rt, "toolbar");
        assert!(
            (bar[0] + bar[2] / 2.0 - w / 2.0).abs() < 1.0,
            "{at}: the bar is centred"
        );
        assert_eq!(h - bottom_of(bar), 20.0, "{at}: 20 from the bottom");
        // Sixteen clear of both cards.
        assert!(
            bar[0] - right_of(layers) >= 16.0 && right[0] - right_of(bar) >= 16.0,
            "{at}: the bar is 16 clear of the cards"
        );
        // Nothing overlaps: the cards, the bar and the status strip.
        let parts = ["layers-card", "right-card", "toolbar", "status-strip"];
        for (i, a) in parts.iter().enumerate() {
            for b in &parts[i + 1..] {
                assert!(
                    !overlap(rect(&rt, a), rect(&rt, b)),
                    "{at}: {a} overlaps {b}"
                );
            }
        }
        // The strip is past the right card and its gap.
        assert_eq!(
            right_of(rect(&rt, "status-strip")),
            w - 12.0 - 288.0 - 16.0,
            "{at}: the strip"
        );
    }
}

#[test]
fn the_activity_tab_is_wider_and_the_canvas_gives_way() {
    for (w, h) in SIZES {
        let mut rt = window((w, h));
        tab(&mut rt, RightTab::Activity);
        let right = rect(&rt, "right-card");
        assert_eq!(right[2], 360.0, "{w}x{h}");
        assert_eq!(
            rect(&rt, "canvas-region"),
            [272.0, 0.0, w - 272.0 - 372.0, h]
        );
        let bar = rect(&rt, "toolbar");
        // The widest bar that is clear of the card at 1280 is 504 points (`measure` tests).
        assert!(bar[2] <= 504.0, "{w}x{h}: the bar is {} wide", bar[2]);
        assert!(
            right[0] - right_of(bar) >= 16.0,
            "{w}x{h}: the bar is clear of the wider card"
        );
        assert!(!overlap(rect(&rt, "status-strip"), bar));
        assert!(!overlap(rect(&rt, "status-strip"), right));
        // The panel of the tab is the one drawn.
        assert!(element(&rt, "activity-body").is_some() && element(&rt, "design-body").is_none());
        assert!(element(&rt, "activity-panel").is_some() && element(&rt, "design-panel").is_none());
    }
}

#[test]
fn option_1_and_option_2_fold_and_open_the_cards_by_the_state_of_the_app_layer() {
    for (w, h) in SIZES {
        let mut rt = window((w, h));
        assert!(rt.state.app.state().panels.layers && rt.state.app.state().panels.properties);

        option_digit(&mut rt, "1");
        assert!(
            !rt.state.app.state().panels.layers,
            "the app layer folded it"
        );
        assert!(element(&rt, "layers-card").is_none() && element(&rt, "layers-panel").is_none());
        // A folded card is 52 high, 16 from the top and the left edge, and holds the toggle that opens it again.
        let folded = rect(&rt, "top-left-card");
        assert_eq!([folded[0], folded[1], folded[3]], [16.0, 16.0, 52.0]);
        assert_eq!(toggled(&rt, "layers-toggle"), Some(false));
        // The canvas takes the room back on the left, the right card stays.
        assert_eq!(
            rect(&rt, "canvas-region"),
            [0.0, 0.0, w - 300.0, h],
            "{w}x{h}"
        );

        option_digit(&mut rt, "2");
        assert!(!rt.state.app.state().panels.properties);
        let folded = rect(&rt, "top-right-card");
        assert_eq!(
            [w - right_of(folded), folded[1], folded[3]],
            [16.0, 16.0, 52.0]
        );
        assert_eq!(rect(&rt, "canvas-region"), [0.0, 0.0, w, h]);
        // The status strip moves to the edge when the right card is folded.
        assert_eq!(right_of(rect(&rt, "status-strip")), w - 24.0);
        assert!(!overlap(rect(&rt, "toolbar"), rect(&rt, "top-right-card")));

        // And back: the same key opens the card, and the layout is the one it was.
        option_digit(&mut rt, "1");
        option_digit(&mut rt, "2");
        assert_eq!(rect(&rt, "layers-card")[2], 260.0);
        assert_eq!(rect(&rt, "right-card")[2], 288.0);
    }
}

#[test]
fn a_press_on_a_toggle_sends_the_panel_action_and_the_layout_follows() {
    let mut rt = window(SIZES[0]);
    press(&mut rt, "layers-toggle");
    assert!(!rt.state.app.state().panels.layers);
    press(&mut rt, "layers-toggle");
    assert!(rt.state.app.state().panels.layers);
    press(&mut rt, "right-toggle");
    assert!(!rt.state.app.state().panels.properties);
    assert!(element(&rt, "top-right-card").is_some());
}

#[test]
fn a_press_on_a_tool_sends_set_tool_and_the_pressed_state_follows_the_app_layer() {
    let mut rt = window(SIZES[0]);
    assert_eq!(rt.state.app.state().tool, Tool::Select);
    press(&mut rt, "tool-rectangle");
    assert_eq!(rt.state.app.state().tool, Tool::Rectangle);
    assert_eq!(toggled(&rt, "tool-rectangle"), Some(true));
    assert_eq!(toggled(&rt, "tool-select"), Some(false));
    act(&mut rt, meldframe_app::Action::SetTool { tool: Tool::Text });
    assert_eq!(toggled(&rt, "tool-text"), Some(true));
    assert_eq!(toggled(&rt, "tool-rectangle"), Some(false));
}

#[test]
fn undo_and_redo_send_their_own_actions_when_the_history_has_something_for_them() {
    let mut rt = window(SIZES[0]);
    act(
        &mut rt,
        meldframe_app::Action::CreateNode {
            kind: meldframe_app::CreateKind::Rectangle,
            x: 10.0,
            y: 10.0,
            parent: None,
            w: None,
            h: None,
        },
    );
    let history = |rt: &common::Rt| {
        let h = &rt.state.app.state().history;
        (h.can_undo, h.can_redo, rt.state.app.nodes().len())
    };
    assert_eq!(history(&rt), (true, false, 1));
    press(&mut rt, "undo");
    assert_eq!(history(&rt), (false, true, 0), "undo took the node back");
    press(&mut rt, "redo");
    assert_eq!(history(&rt), (true, false, 1), "redo brought it again");
}
