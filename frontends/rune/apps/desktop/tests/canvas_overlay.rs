//! The overlay of the canvas (E8.3.2, first of three slices): the selection box and its handles, the hover and what a gesture
//! shows, on the real `Runtime`. Every rectangle is read from the element tree and compared with what the app layer's own
//! functions give for the same state; no number is typed in beside them.

use meldframe_app::layout::canvas_overlay::{
    HANDLE_SIZE, handle_position, selection_box, slot_segment, visible_handles,
};
use meldframe_app::{Action, CameraOp, Point, PointerPreview};
use meldframe_camera::{Rect, rect_to_screen, to_screen};
use meldframe_desktop::{State, headless};
use meldframe_ui_rune::BAR_HEIGHT;
use rune::Runtime;

mod common;
use common::golden;
use common::rig::*;

#[test]
fn the_selection_box_and_the_handles_are_the_ones_the_app_layer_gives() {
    let mut rt = runtime(fixture);
    assert!(
        !keys(&rt).contains(&"overlay".to_string()),
        "nothing is selected, so nothing is drawn over the scene"
    );
    // Once at the home camera and once panned and zoomed: the box follows the camera and the handles keep their size.
    for op in [
        None,
        Some(CameraOp::Pan { dx: 40.0, dy: 25.0 }),
        Some(CameraOp::ZoomAt {
            factor: 2.0,
            at: Point { x: 100.0, y: 100.0 },
        }),
    ] {
        if let Some(op) = op {
            act(&mut rt, vec![camera(op)]);
        }
        let c = app(&rt).state().camera;
        let r1 = app(&rt).world_rect("r1").expect("r1 is in the scene");
        let at = to_screen(
            &c,
            Point {
                x: r1.x + 5.0,
                y: r1.y + 5.0,
            },
        );
        click(&mut rt, at.x as f32, at.y as f32);
        assert_eq!(app(&rt).state().selection, ["r1"]);

        let world = app(&rt).selection_rect().expect("a selection has a box");
        let b = selection_box(&c, &[world]).expect("on the screen");
        assert_rect(&rt, "selection", &b);
        let offered = visible_handles(&b);
        let drawn: Vec<String> = keys(&rt)
            .into_iter()
            .filter(|k| k.starts_with("handle-"))
            .collect();
        assert_eq!(drawn.len(), offered.len(), "{drawn:?}");
        for h in offered {
            let p = handle_position(&b, h);
            let side = HANDLE_SIZE;
            let key = format!("handle-{}", format!("{h:?}").to_lowercase());
            assert_rect(
                &rt,
                &key,
                &Rect {
                    x: p.x - side / 2.0,
                    y: p.y - side / 2.0,
                    w: side,
                    h: side,
                },
            );
        }
    }
    // None of it is the scene: the shape was built once.
    assert_eq!(rt.state.shape().builds(), 1);
}

#[test]
fn a_box_too_small_for_edge_handles_gets_the_corners_only_as_the_app_layer_says() {
    let mut rt = runtime(fixture);
    act(
        &mut rt,
        vec![
            camera(CameraOp::ZoomAt {
                factor: 0.1,
                at: Point { x: 0.0, y: 0.0 },
            }),
            Action::Select {
                ids: vec!["r1".into()],
            },
        ],
    );
    let c = app(&rt).state().camera;
    let b = selection_box(&c, &[app(&rt).selection_rect().unwrap()]).unwrap();
    let offered = visible_handles(&b);
    assert_eq!(offered.len(), 4, "a box of {} by {} points", b.w, b.h);
    let drawn = keys(&rt)
        .into_iter()
        .filter(|k| k.starts_with("handle-"))
        .count();
    assert_eq!(drawn, offered.len());
}

#[test]
fn the_hover_outlines_the_node_the_app_layer_says_is_under_the_pointer() {
    let mut rt = runtime(fixture);
    click(&mut rt, 120.0, 120.0); // r1 is selected
    rt.pointer_move(500.0, BAR_HEIGHT + 150.0); // over r2
    rt.frame(0.0);
    let id = app(&rt).state().pointer.hover.clone().expect("a hover");
    assert_eq!(id, "r2");
    let c = app(&rt).state().camera;
    assert_rect(
        &rt,
        "hover",
        &rect_to_screen(&c, &app(&rt).world_rect("r2").unwrap()),
    );

    // Over the selected node the selection box is drawn and the hover is not; over nothing neither is.
    rt.pointer_move(120.0, BAR_HEIGHT + 120.0);
    rt.frame(0.0);
    assert!(!keys(&rt).contains(&"hover".to_string()));
    rt.pointer_leave();
    rt.frame(0.0);
    assert_eq!(app(&rt).state().pointer.hover, None);
    assert!(!keys(&rt).contains(&"hover".to_string()));
    assert_eq!(rt.state.shape().builds(), 1, "a hover rebuilds no shape");
}

#[test]
fn a_marquee_is_drawn_from_the_preview_of_the_app_layer_and_ends_with_the_release() {
    let mut rt = runtime(fixture);
    // From empty canvas (below the page) up over the card.
    press(&mut rt, 20.0, 590.0);
    drag_to(&mut rt, 300.0, 400.0);
    drag_to(&mut rt, 420.0, 90.0);
    let Some(PointerPreview::Marquee { rect: world }) = app(&rt).pointer_preview() else {
        panic!(
            "the app layer shows a marquee: {:?}",
            app(&rt).state().pointer
        );
    };
    let c = app(&rt).state().camera;
    assert_rect(&rt, "marquee", &rect_to_screen(&c, &world));

    release(&mut rt, 420.0, 90.0);
    assert!(!keys(&rt).contains(&"marquee".to_string()));
    assert!(
        !app(&rt).state().selection.is_empty(),
        "what the marquee covered is selected by the app layer's rule"
    );
}

#[test]
fn a_marquee_is_drawn_through_a_zoomed_camera() {
    let mut rt = runtime(fixture);
    act(
        &mut rt,
        vec![camera(CameraOp::ZoomAt {
            factor: 0.5,
            at: Point { x: 0.0, y: 0.0 },
        })],
    );
    press(&mut rt, 20.0, 400.0);
    drag_to(&mut rt, 300.0, 100.0);
    let Some(PointerPreview::Marquee { rect: world }) = app(&rt).pointer_preview() else {
        panic!("a marquee");
    };
    let c = app(&rt).state().camera;
    let shown = rect_to_screen(&c, &world);
    assert!(
        (shown.w - 280.0).abs() < 1e-6,
        "the box on the screen is as wide as the drag: {shown:?}"
    );
    assert_rect(&rt, "marquee", &shown);
}

#[test]
fn a_drag_of_a_flow_child_shows_the_insertion_line_and_no_node_follows() {
    let mut rt = runtime(flow);
    // c1 is the first child of the column (50 by 20, inside its padding); drag it down past the second one.
    click(&mut rt, 30.0, 25.0);
    assert_eq!(app(&rt).state().selection, ["c1"]);
    press(&mut rt, 30.0, 25.0);
    drag_to(&mut rt, 32.0, 35.0);
    drag_to(&mut rt, 34.0, 60.0);
    let Some(PointerPreview::Move { follow, slot, .. }) = app(&rt).pointer_preview() else {
        panic!("a drag of nodes: {:?}", app(&rt).state().pointer.gesture);
    };
    let c = app(&rt).state().camera;
    // A child of the flow moves as a block: its box stays where it is drawn and the line says where it would land, so the app
    // layer names no node that follows the pointer. Whatever it names is drawn, and nothing else is.
    assert!(follow.is_empty(), "{follow:?}");
    assert!(!keys(&rt).iter().any(|k| k.starts_with("follow-")));

    let slot = slot.expect("a drop in a flow has a slot");
    let (from, to) = slot_segment(&c, &slot.line);
    let got = rect(&rt, "insertion").expect("the insertion line");
    // The line is thicker than the segment on its thin axis and runs the whole length on the other, about the same centre.
    let (mx, my) = ((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    let centre = [got[0] + got[2] / 2.0, got[1] - BAR_HEIGHT + got[3] / 2.0];
    assert!(
        (f64::from(centre[0]) - mx).abs() < 0.01 && (f64::from(centre[1]) - my).abs() < 0.01,
        "{got:?} vs {from:?} {to:?}"
    );
    assert!(f64::from(got[2]) >= to.x - from.x - 0.01 && f64::from(got[3]) >= to.y - from.y - 0.01);

    release(&mut rt, 34.0, 60.0);
    assert!(!keys(&rt).contains(&"insertion".to_string()));
    assert!(!keys(&rt).iter().any(|k| k.starts_with("follow-")));
}

#[test]
fn a_drag_of_a_handle_shows_the_box_the_resize_would_leave() {
    let mut rt = runtime(fixture);
    click(&mut rt, 120.0, 120.0);
    let c = app(&rt).state().camera;
    let b = selection_box(&c, &[app(&rt).selection_rect().unwrap()]).unwrap();
    let se = handle_position(&b, meldframe_app::Handle::Se);
    press(&mut rt, se.x as f32, se.y as f32);
    drag_to(&mut rt, se.x as f32 + 30.0, se.y as f32 + 20.0);
    let Some(PointerPreview::Resize(p)) = app(&rt).pointer_preview() else {
        panic!("a resize: {:?}", app(&rt).state().pointer.gesture);
    };
    assert_eq!(p.id, "r1");
    assert_rect(&rt, "resize", &rect_to_screen(&c, &p.world));
    release(&mut rt, se.x as f32 + 30.0, se.y as f32 + 20.0);
    assert!(!keys(&rt).contains(&"resize".to_string()));
}

#[test]
fn a_free_node_follows_the_pointer_and_a_cancelled_drag_leaves_the_file_as_it_was() {
    let mut rt = runtime(fixture);
    click(&mut rt, 120.0, 120.0);
    // A press inside the selection box, where the overlay's box is, reaches the canvas: the overlay takes no press, so it starts
    // a drag of the node.
    press(&mut rt, 130.0, 130.0);
    drag_to(&mut rt, 160.0, 150.0);
    let Some(PointerPreview::Move { follow, dx, dy, .. }) = app(&rt).pointer_preview() else {
        panic!("a drag of nodes: {:?}", app(&rt).state().pointer.gesture);
    };
    assert_eq!(
        follow,
        ["r1"],
        "a node that is in no flow follows the pointer"
    );
    let c = app(&rt).state().camera;
    let r = app(&rt).world_rect("r1").unwrap();
    assert_rect(
        &rt,
        "follow-r1",
        &rect_to_screen(
            &c,
            &Rect {
                x: r.x + dx,
                y: r.y + dy,
                ..r
            },
        ),
    );

    // Escape, or the window losing the pointer, ends the drag as a cancel: Rune says so and the app layer drops the gesture.
    rt.cancel_pointer();
    rt.frame(0.0);
    assert_eq!(app(&rt).pointer_preview(), None, "the gesture is abandoned");
    assert!(!keys(&rt).iter().any(|k| k.starts_with("follow-")));
    assert_eq!(node_x(&rt, "r1"), 10.0, "and the file is as it was");
}

fn node_x(rt: &Runtime<State>, id: &str) -> f64 {
    app(rt)
        .nodes()
        .iter()
        .find(|n| n.id == id)
        .expect("the node")
        .x
}

#[test]
fn the_overlay_tree_is_a_golden_and_is_stable_across_two_runs() {
    // A zoomed and panned camera, a selection and a hover: the scene element's rect and scale, the selection box, its handles
    // and the hover outline, each at the rectangle the app layer gave.
    let state = || {
        let mut s = fixture();
        s.act(camera(CameraOp::SetViewport { w: 900.0, h: 600.0 }));
        s.act(camera(CameraOp::ZoomAt {
            factor: 1.5,
            at: Point { x: 0.0, y: 0.0 },
        }));
        s.act(camera(CameraOp::Pan {
            dx: 20.0,
            dy: -10.0,
        }));
        s.act(Action::Select {
            ids: vec!["r1".into()],
        });
        s
    };
    let draw = || {
        let mut rt = runtime(state);
        let c = app(&rt).state().camera;
        let at = to_screen(&c, Point { x: 500.0, y: 150.0 });
        rt.pointer_move(at.x as f32, at.y as f32 + BAR_HEIGHT);
        rt.frame(0.0);
        headless::tree_text(&rt)
    };
    let (first, second) = (draw(), draw());
    assert_eq!(first, second);
    assert!(first.contains("\"key\": \"hover\"") && first.contains("\"key\": \"handle-se\""));
    golden("tree_overlay.json", first.as_bytes());
}
