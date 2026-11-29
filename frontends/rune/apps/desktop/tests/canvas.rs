//! The camera of the canvas (E8.3.2, first of three slices) on the real `Runtime` with no window and no GPU: the size the host
//! reports, a pan and a zoom that move the drawn scene and rebuild nothing, a press through the camera, and the wheel and the
//! pinch as the camera actions the app layer decides.

use meldframe_app::{Action, App, CameraOp, Point, ZoomCommand};
use meldframe_camera::to_screen;
use meldframe_desktop::WINDOW_SIZE;
use meldframe_ui_rune::BAR_HEIGHT;
use rune::{MagnifyEvent, WheelEvent};

#[allow(dead_code)]
mod common;
use common::fixture_nodes;
use common::rig::*;

/// The size of the canvas the app layer was told: the window less the bar.
fn canvas_size() -> (f32, f32) {
    (WINDOW_SIZE.0, WINDOW_SIZE.1 - BAR_HEIGHT)
}

#[test]
fn the_size_of_the_canvas_goes_to_the_app_layer_once_the_host_is_laid_out() {
    let rt = runtime(fixture);
    let (w, h) = canvas_size();
    let v = app(&rt).state().viewport;
    assert_eq!((v.w as f32, v.h as f32), (w, h));
}

#[test]
fn a_pan_and_a_zoom_move_the_drawn_scene_through_the_camera_and_rebuild_nothing() {
    let mut rt = runtime(fixture);
    let (builds, epoch, resolves) = (
        rt.state.shape().builds(),
        app(&rt).scene_epoch(),
        app(&rt).scene_resolves(),
    );
    let home = rect(&rt, "canvas").expect("the scene canvas");
    assert!(
        near(home, [0.0, BAR_HEIGHT, 900.0, 600.0]),
        "home: {home:?}"
    );

    for op in [
        CameraOp::Pan { dx: 30.0, dy: 20.0 },
        CameraOp::Zoom {
            command: ZoomCommand::In,
        },
        CameraOp::ZoomAt {
            factor: 2.0,
            at: Point { x: 300.0, y: 200.0 },
        },
    ] {
        act(&mut rt, vec![camera(op)]);
        let c = app(&rt).state().camera;
        let e = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("canvas"))
            .expect("the scene canvas");
        // The world origin is where `to_screen` puts it, and one world unit is `zoom` points: the element is the home one
        // scaled about its top left corner and moved there.
        let at = to_screen(&c, Point { x: 0.0, y: 0.0 });
        let (w, h) = canvas_size();
        let want = [
            at.x as f32,
            at.y as f32 + BAR_HEIGHT,
            w * c.zoom as f32,
            h * c.zoom as f32,
        ];
        assert!(
            near(e.rect, want),
            "{c:?}: drawn at {:?}, not {want:?}",
            e.rect
        );
        assert!((e.scale - c.zoom as f32).abs() < 1e-6);
    }
    assert!(app(&rt).state().camera.zoom > 1.0);

    // The scene did not change, so nothing about it was worked out again: the shape is the one built at the start.
    assert_eq!(rt.state.shape().builds(), builds, "no rebuild of the shape");
    assert_eq!(app(&rt).scene_epoch(), epoch, "the epoch did not move");
    assert_eq!(app(&rt).scene_resolves(), resolves, "no layout work");

    // An edit still does, with the camera where it is.
    let before = rt.state.shape().builds();
    act(
        &mut rt,
        vec![Action::Move {
            id: "r2".into(),
            x: 460.0,
            y: 120.0,
        }],
    );
    assert_eq!(rt.state.shape().builds(), before + 1);
}

#[test]
fn a_press_reaches_the_node_under_it_through_the_camera() {
    let mut rt = runtime(fixture);
    act(
        &mut rt,
        vec![camera(CameraOp::Pan {
            dx: 200.0,
            dy: 100.0,
        })],
    );
    // `r2` is at (450, 120) in the world, 200 by 80: with the world moved by (200, 100) a point at its middle on the screen is
    // (750, 260), and the app layer's own mapping says the same.
    let c = app(&rt).state().camera;
    let on_screen = to_screen(&c, Point { x: 550.0, y: 160.0 });
    click(&mut rt, on_screen.x as f32, on_screen.y as f32);
    assert_eq!(app(&rt).state().selection, ["r2"]);
}

#[test]
fn the_wheel_and_the_pinch_are_camera_actions_the_app_layer_decides() {
    let mut rt = runtime(fixture);
    let mut twin = App::new("user:twin", "twin", 1, fixture_nodes(), 0).expect("loads");
    twin.dispatch(camera(CameraOp::SetViewport { w: 900.0, h: 600.0 }));

    // Two fingers moving the content down and to the right by (12, 30): Rune's delta is where the content goes.
    rt.wheel_event(WheelEvent::new(12.0, 30.0).at(300.0, BAR_HEIGHT + 200.0));
    rt.frame(0.0);
    twin.dispatch(canvas_ui_rune::wheel(
        &WheelEvent::new(12.0, 30.0).at(300.0, 200.0),
    ));
    assert_eq!(app(&rt).state().camera, twin.state().camera);
    let moved = app(&rt).state().camera;
    assert_eq!(
        (moved.x, moved.y, moved.zoom),
        (12.0, 30.0, 1.0),
        "the content follows the fingers"
    );

    // A pinch of +50% around a point: the world point under it stays under it, which is the app layer's rule.
    rt.magnify_event(MagnifyEvent::new(0.5).at(300.0, BAR_HEIGHT + 200.0));
    rt.frame(0.0);
    twin.dispatch(camera(CameraOp::ZoomAt {
        factor: 1.5,
        at: Point { x: 300.0, y: 200.0 },
    }));
    assert_eq!(app(&rt).state().camera, twin.state().camera);
    assert!((app(&rt).state().camera.zoom - 1.5).abs() < 1e-9);
    assert_eq!(
        rt.state.shape().builds(),
        1,
        "a camera input rebuilds nothing"
    );
}
