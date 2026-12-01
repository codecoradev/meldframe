//! "Nothing else answers a hit" (E8.3.2): the host of the canvas is the one element that takes the pointer, the wheel and the pinch
//! over the canvas, whatever is drawn there. Every piece of the canvas (the shapes and the elements of the scene, the selection
//! box and its handles, the hover outline, the marquee, the nodes that follow the pointer) is a passive layer over it. That is
//! asked of the real window with Rune's own picking, which finds the topmost element at a point that takes input
//! (`Pick::interactive`), and with the real synthetic events: a wheel and a pinch over a piece reach the app layer as the
//! camera actions of the canvas, which no piece took.
//!
//! What it does not show: a key event (the shell has no key handler on the canvas yet), a touch, a pen, and a real trackpad.

use meldframe_app::{Action, App, CameraOp, Point};
use meldframe_desktop::State;
use meldframe_protocol::Node;
use meldframe_ui_rune::BAR_HEIGHT;
use rune::{ElementInfo, MagnifyEvent, Pick, Runtime, WheelEvent};
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::rig::*;

/// The scene of the fixture with a box that is an element of its own under each kind of thing the canvas draws: a gradient, a
/// shadow and a clip that cuts.
fn nodes() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "x": 0, "y": 0, "w": 800, "h": 560, "fill": "#f4f4f5"},
        {"id": "f1", "type": "frame", "parentId": "root", "x": 100, "y": 100, "w": 300, "h": 200, "fill": "#ffffff", "radius": 12, "clip": true},
        {"id": "r1", "type": "rect", "parentId": "f1", "x": 10, "y": 10, "w": 50, "h": 40, "fill": "#3366cc", "shadows": [{"x": 4, "y": 4, "blur": 6, "spread": 0, "color": "#00000040"}]},
        {"id": "out", "type": "rect", "parentId": "f1", "x": 250, "y": 150, "w": 120, "h": 80, "fill": "#33cc66"},
        {"id": "r2", "type": "rect", "parentId": "root", "x": 450, "y": 120, "w": 200, "h": 80, "radius": 40, "gradient": {"kind": "linear", "angle": 90, "stops": [{"pos": 0, "color": "#cc3366"}, {"pos": 1, "color": "#3366cc"}]}}
    ]))
    .expect("parses")
}

fn state() -> State {
    State::with_nodes(nodes(), true)
}

/// The elements under the host of the canvas, with their keys.
fn pieces(rt: &Runtime<State>) -> (ElementInfo, Vec<ElementInfo>) {
    let all = rt.elements();
    let host = all
        .iter()
        .position(|e| e.key.as_deref() == Some("canvas-host"))
        .expect("the host of the canvas");
    let under = |mut i: usize| {
        while let Some(p) = all[i].parent {
            if p == host {
                return true;
            }
            i = p;
        }
        false
    };
    let inside = (0..all.len()).filter(|&i| under(i)).map(|i| all[i].clone());
    (all[host].clone(), inside.collect())
}

fn centre(e: &ElementInfo) -> (f32, f32) {
    (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0)
}

fn inside(host: &ElementInfo, (x, y): (f32, f32)) -> bool {
    let r = host.rect;
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

/// Asks, for each piece with a size that lies in the host, who takes a press at its centre, and returns the keys of the pieces
/// that were asked. The piece is the topmost element there (it is drawn over the canvas), and the interactive answer is the host.
#[track_caller]
fn the_host_takes_every_hit(rt: &Runtime<State>) -> Vec<String> {
    let (host, pieces) = pieces(rt);
    let mut asked = Vec::new();
    for piece in pieces.iter().filter(|p| p.rect[2] > 0.0 && p.rect[3] > 0.0) {
        let at = centre(piece);
        if !inside(&host, at) {
            continue;
        }
        let key = piece.key.clone().unwrap_or_default();
        let taken = rt
            .element_at_with(at.0, at.1, Pick::new().interactive(true))
            .unwrap_or_else(|| panic!("nothing takes a hit at the centre of {key}"));
        assert_eq!(
            taken.key(),
            Some("canvas-host"),
            "{key} at {at:?} answers a hit, or something over it does: {taken:?}"
        );
        asked.push(key);
    }
    asked
}

#[test]
fn only_the_host_of_the_canvas_takes_a_hit_wherever_the_canvas_draws_something() {
    let mut rt = runtime(state);
    // A selection with its handles and a hover over the gradient box.
    click(&mut rt, 120.0, 120.0);
    assert_eq!(app(&rt).state().selection, ["r1"]);
    rt.pointer_move(500.0, BAR_HEIGHT + 150.0);
    rt.frame(0.0);
    let asked = the_host_takes_every_hit(&rt);
    for key in ["selection", "handle-se", "hover", "canvas"] {
        assert!(asked.iter().any(|k| k == key), "{key} was asked: {asked:?}");
    }
    // The scene's own pieces are asked too: the shapes, the element of the gradient, the shadow and the clip that cuts.
    for prefix in ["run-", "box-r2", "shadow-r1", "box-f1"] {
        assert!(
            asked.iter().any(|k| k.starts_with(prefix)),
            "{prefix} was asked: {asked:?}"
        );
    }

    // A marquee that goes on.
    press(&mut rt, 20.0, 590.0);
    drag_to(&mut rt, 300.0, 400.0);
    drag_to(&mut rt, 420.0, 90.0);
    assert!(the_host_takes_every_hit(&rt).iter().any(|k| k == "marquee"));
    release(&mut rt, 420.0, 90.0);

    // The nodes that follow the pointer in a drag.
    click(&mut rt, 120.0, 120.0);
    press(&mut rt, 130.0, 130.0);
    drag_to(&mut rt, 160.0, 150.0);
    assert!(
        the_host_takes_every_hit(&rt)
            .iter()
            .any(|k| k.starts_with("follow-"))
    );
}

#[test]
fn the_bar_is_not_the_canvas_and_the_canvas_is_not_the_bar() {
    let rt = runtime(state);
    let (host, _) = pieces(&rt);
    let taken = |x: f32, y: f32| rt.element_at_with(x, y, Pick::new().interactive(true));
    let over_canvas = taken(host.rect[0] + 5.0, host.rect[1] + 5.0).expect("the host");
    assert_eq!(over_canvas.key(), Some("canvas-host"));
    // Over the bar a control takes the hit, or nothing does; never the canvas.
    let over_bar = taken(host.rect[0] + 5.0, BAR_HEIGHT / 2.0);
    assert_ne!(over_bar.as_ref().and_then(|p| p.key()), Some("canvas-host"));
}

#[test]
fn a_wheel_and_a_pinch_over_a_piece_of_the_canvas_are_the_camera_actions_of_the_canvas() {
    let mut rt = runtime(state);
    click(&mut rt, 120.0, 120.0);
    // The point of each piece to try: a handle (an overlay piece), the box of the selection, and the gradient box (an element
    // of the scene). The camera moves between them, so a piece is looked up when its turn comes.
    let point = |rt: &Runtime<State>, key: &str| {
        let (host, pieces) = pieces(rt);
        let p = pieces
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no piece {key}"));
        let at = centre(p);
        assert!(inside(&host, at), "{key} is in the window at {at:?}");
        // The piece, or the overlay that is pinned over the whole canvas, is the topmost thing there, so the events below really
        // are over passive layers.
        let top = rt.element_at(at.0, at.1).expect("an element");
        assert!(
            top.key() == Some(key) || top.key() == Some("overlay"),
            "{key} is under {top:?} at its centre"
        );
        at
    };
    let mut twin = App::new("user:twin", "twin", 1, nodes(), 0).expect("loads");
    twin.dispatch(Action::Camera {
        op: CameraOp::SetViewport { w: 900.0, h: 600.0 },
    });
    twin.dispatch(Action::Select {
        ids: vec!["r1".into()],
    });
    for key in ["handle-se", "selection", "box-r2"] {
        let (x, y) = point(&rt, key);
        let at = (x, y - BAR_HEIGHT);
        rt.wheel_event(WheelEvent::new(7.0, -9.0).at(x, y));
        rt.frame(0.0);
        twin.dispatch(canvas_ui_rune::wheel(
            &WheelEvent::new(7.0, -9.0).at(at.0, at.1),
        ));
        assert_eq!(
            app(&rt).state().camera,
            twin.state().camera,
            "a wheel over {key} is the canvas's"
        );
        rt.magnify_event(MagnifyEvent::new(0.25).at(x, y));
        rt.frame(0.0);
        twin.dispatch(Action::Camera {
            op: CameraOp::ZoomAt {
                factor: 1.25,
                at: Point {
                    x: f64::from(at.0),
                    y: f64::from(at.1),
                },
            },
        });
        assert_eq!(
            app(&rt).state().camera,
            twin.state().camera,
            "a pinch over {key} is the canvas's"
        );
    }
    let c = app(&rt).state().camera;
    assert!(c.zoom > 1.2, "the pinches zoomed the camera: {c:?}");
    assert_ne!((c.x, c.y), (0.0, 0.0), "and the wheel panned it");
    assert_eq!(rt.state.shape().builds(), 1, "none of it built the scene");
}
