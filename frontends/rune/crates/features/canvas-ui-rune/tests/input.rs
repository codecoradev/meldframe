//! What the canvas sends the app layer for the wheel, the pinch, the size and the modifier keys, and what it draws over the scene
//! when nothing is selected. The rules these inputs come to (a pan, a zoom around a point, the limits) are the app layer's and are
//! tested there; here is only the mapping from Rune's events to its actions.

use canvas_ui_rune::{magnify, modifiers, overlay, viewport, wheel};
use meldframe_app::{Action, App, CameraOp, Modifiers, Point, Wheel, WheelUnit};
use rune::{MagnifyEvent, Mods, WheelEvent};

fn op(a: Action) -> CameraOp {
    match a {
        Action::Camera { op } => op,
        other => panic!("not a camera action: {other:?}"),
    }
}

#[test]
fn a_wheel_event_turns_rune_s_direction_into_the_web_s_and_keeps_the_point() {
    // Rune's delta is where the content goes; the app layer's is the web's delta, the other way.
    let e = WheelEvent::new(12.0, -30.0).at(300.0, 200.0);
    assert_eq!(
        op(wheel(&e)),
        CameraOp::Wheel {
            wheel: Wheel {
                dx: -12.0,
                dy: 30.0,
                unit: WheelUnit::Pixel,
                mods: Modifiers::default()
            },
            at: Point { x: 300.0, y: 200.0 }
        }
    );
}

#[test]
fn a_wheel_with_a_command_key_carries_it_so_the_app_layer_decides_to_zoom() {
    let mods = Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    };
    let CameraOp::Wheel { wheel: w, .. } = op(wheel(&WheelEvent::new(0.0, 5.0).mods(mods))) else {
        panic!("a wheel");
    };
    assert!(w.mods.command(), "{:?}", w.mods);
    // On a Mac Command is `cmd` and `logo`, with no Ctrl: the app layer takes either key as the command key.
    let mac = Mods {
        cmd: true,
        logo: true,
        ..Mods::default()
    };
    assert!(modifiers(mac).command());
    assert!(!modifiers(Mods::default()).command());
    assert!(
        modifiers(Mods {
            shift: true,
            ..Mods::default()
        })
        .shift
    );
    assert!(
        modifiers(Mods {
            alt: true,
            ..Mods::default()
        })
        .alt
    );
}

#[test]
fn a_pinch_zooms_by_one_plus_the_delta_around_its_point_and_a_collapse_is_not_sent() {
    let e = MagnifyEvent::new(0.25).at(40.0, 50.0);
    assert_eq!(
        op(magnify(&e).expect("a zoom")),
        CameraOp::ZoomAt {
            factor: 1.25,
            at: Point { x: 40.0, y: 50.0 }
        }
    );
    assert!(
        magnify(&MagnifyEvent::new(-1.0)).is_none(),
        "a factor of 0 is refused by the app layer, so it is not sent"
    );
    assert!(magnify(&MagnifyEvent::new(-2.0)).is_none());
    assert!(magnify(&MagnifyEvent::new(f32::NAN)).is_none());
}

#[test]
fn the_size_of_the_canvas_is_a_set_viewport() {
    assert_eq!(
        op(viewport(900.0, 600.0)),
        CameraOp::SetViewport { w: 900.0, h: 600.0 }
    );
}

#[test]
fn nothing_selected_and_no_gesture_draws_no_overlay() {
    let app = App::new("user:test", "test", 1, Vec::new(), 0).expect("an empty file loads");
    assert!(overlay(&app).is_none());
}
