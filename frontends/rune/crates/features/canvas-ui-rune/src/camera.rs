//! The camera of the app layer applied to the scene element, and the wheel, the pinch and the size of the canvas as camera
//! actions.
//!
//! The camera is a transform on the cached element and not a rebuild of the shape: the shape is in world units (`paint`), and
//! `place` scales the element about its top left corner by the zoom and shifts it by where the world origin is on the screen
//! (`meldframe_camera::to_screen`, the one mapping, so the shift is that function's answer for the origin and not a formula of
//! this crate). A pan or a zoom therefore changes two numbers of an element that shares its shape: `App::scene_epoch` does
//! not move, `SceneShape::builds` does not count, and no box is worked out again. The element carries no spring (`Spring::NONE`):
//! the camera is where the app layer says it is on the frame it is drawn. The host clips what the scale pushes out of the canvas.
//! A stroke is drawn at the zoom too, as a border in the world is on the web canvas.

use meldframe_app::{Action, Camera, CameraOp, Modifiers, Point, Wheel, WheelUnit};
use meldframe_camera::to_screen;
use rune::{El, MagnifyEvent, Mods, Spring, WheelEvent};

/// The element drawn through `camera`: scaled by its zoom about its top left corner and moved to where the world origin is on
/// the screen. The element keeps its layout size, so the host's clip is what cuts it.
pub fn place(element: El, camera: &Camera) -> El {
    let home = to_screen(camera, Point { x: 0.0, y: 0.0 });
    element
        .motion(Spring::NONE)
        .origin(0.0, 0.0)
        .scale(camera.zoom as f32)
        .offset(home.x as f32, home.y as f32)
}

/// The modifier keys Rune reports as the app layer's. Command is Rune's `cmd` (Command on a Mac, Ctrl elsewhere), which the app
/// layer takes as either of its two command keys.
pub fn modifiers(m: Mods) -> Modifiers {
    Modifiers {
        ctrl: m.ctrl,
        meta: m.logo || (m.cmd && !m.ctrl),
        alt: m.alt,
        shift: m.shift,
    }
}

/// The canvas has this size, in points: `AppState::viewport`, which fit and the page unit of a wheel read.
pub fn viewport(width: f32, height: f32) -> Action {
    Action::Camera {
        op: CameraOp::SetViewport {
            w: f64::from(width),
            h: f64::from(height),
        },
    }
}

/// A wheel or a two-finger scroll at a point of the canvas. Rune's delta is how far the content moves (positive right and
/// down); the app layer's is the web's `deltaX` and `deltaY`, which are the other way, so the signs turn here and the rule that
/// says what it means (a pan, or a zoom with a command key held) stays the app layer's.
pub fn wheel(e: &WheelEvent) -> Action {
    Action::Camera {
        op: CameraOp::Wheel {
            wheel: Wheel {
                dx: -f64::from(e.dx),
                dy: -f64::from(e.dy),
                unit: WheelUnit::Pixel,
                mods: modifiers(e.mods),
            },
            at: Point {
                x: f64::from(e.x),
                y: f64::from(e.y),
            },
        },
    }
}

/// A pinch, or Ctrl and the wheel, at a point: the zoom is multiplied by `1 + delta` around the point. None when that factor is
/// not above 0, which the app layer would refuse.
pub fn magnify(e: &MagnifyEvent) -> Option<Action> {
    let factor = 1.0 + f64::from(e.delta);
    (factor.is_finite() && factor > 0.0).then(|| Action::Camera {
        op: CameraOp::ZoomAt {
            factor,
            at: Point {
                x: f64::from(e.x),
                y: f64::from(e.y),
            },
        },
    })
}
