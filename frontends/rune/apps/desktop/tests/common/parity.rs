//! What the parity tests of the editor root share beyond `design`: a pointer on the canvas of the editor window (the canvas is
//! between the cards, so a point of the canvas is the host's origin plus the camera's mapping), the undo and redo keys as a window
//! gets them, and the nodes of the app layer by id.

use super::design::{Rt, must, settle};
use meldframe_app::Point;
use meldframe_camera::to_screen;
use meldframe_protocol::Node;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode};

/// A point of the world as a point of the window: the camera maps it into the canvas, and the canvas starts at its host's origin.
pub fn on_window(rt: &Rt, world: (f64, f64)) -> (f32, f32) {
    let host = must(rt, "canvas-host").rect;
    let at = to_screen(
        &rt.state.app().state().camera,
        Point {
            x: world.0,
            y: world.1,
        },
    );
    (host[0] + at.x as f32, host[1] + at.y as f32)
}

/// A drag with the pointer from one world point to another: a press, two moves and a release, as a person's hand makes it.
pub fn drag(rt: &mut Rt, from: (f64, f64), to: (f64, f64)) {
    let (fx, fy) = on_window(rt, from);
    let (tx, ty) = on_window(rt, to);
    rt.pointer_down(fx, fy);
    settle(rt);
    rt.pointer_move((fx + tx) / 2.0, (fy + ty) / 2.0);
    settle(rt);
    rt.pointer_move(tx, ty);
    settle(rt);
    rt.pointer_up(tx, ty);
    settle(rt);
}

/// A click on a world point.
pub fn click_world(rt: &mut Rt, at: (f64, f64)) {
    let (x, y) = on_window(rt, at);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn control() -> Mods {
    Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    }
}

/// Control and Z, as a window on Linux gets it.
pub fn undo_key(rt: &mut Rt) {
    rt.key_with(
        KeyEvent {
            key: Key::Command('z'),
            mods: control(),
        },
        PhysicalKeyCode::KeyZ,
        None,
    );
    settle(rt);
}

/// Control, Shift and Z.
pub fn redo_key(rt: &mut Rt) {
    rt.key_with(
        KeyEvent {
            key: Key::Command('z'),
            mods: Mods {
                shift: true,
                ..control()
            },
        },
        PhysicalKeyCode::KeyZ,
        None,
    );
    settle(rt);
}

/// Tab until the focus is on the element keyed `key`, as a person with a keyboard gets there. Fails after a hundred presses.
#[track_caller]
pub fn tab_to(rt: &mut Rt, key: &str) {
    for _ in 0..100 {
        super::design::press(rt, Key::Tab);
        if super::design::focused(rt).as_deref() == Some(key) {
            return;
        }
    }
    panic!("the focus never reached {key}");
}

/// The node `id` of the app layer, if it is in the file.
pub fn node(rt: &Rt, id: &str) -> Option<Node> {
    rt.state.app().nodes().iter().find(|n| n.id == id).cloned()
}

/// A node as JSON without the fields that follow from where it was made (its id, its place among siblings), for a comparison of two
/// nodes made by two ways.
pub fn shape_of(n: &Node) -> serde_json::Value {
    let mut v = serde_json::to_value(n).expect("a node is data");
    if let Some(o) = v.as_object_mut() {
        for k in ["id", "pos", "name"] {
            o.remove(k);
        }
    }
    v
}
