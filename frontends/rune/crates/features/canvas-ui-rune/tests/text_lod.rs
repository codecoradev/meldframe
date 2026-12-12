//! The level of detail of the texts: a text that would be a few pixels high is not an element, and the scene is built again only
//! where the zoom crosses a font size of the scene, never for a pan or a zoom between two sizes.

use canvas_ui_rune::LoadedAssets;
use meldframe_app::{Action, CameraOp, Point};
use rune::Runtime;
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, act, mini, runtime};

const SCENE: &str = include_str!("scenes/text_lod.json");

fn window() -> Runtime<Mini> {
    runtime(mini(SCENE, Rc::new(LoadedAssets::default())))
}

fn has(rt: &Runtime<Mini>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

/// Zoom to `zoom` (absolute) around the middle of the canvas.
fn zoom_to(rt: &mut Runtime<Mini>, zoom: f64) {
    let now = rt.state.app.state().camera.zoom;
    act(
        rt,
        vec![Action::Camera {
            op: CameraOp::ZoomAt {
                factor: zoom / now,
                at: Point { x: 200.0, y: 150.0 },
            },
        }],
    );
}

#[test]
fn a_text_under_a_few_pixels_is_not_drawn_and_the_scene_is_built_only_where_a_size_is_crossed() {
    let mut rt = window();
    assert!(has(&rt, "text-small") && has(&rt, "text-large"), "at 100%");
    let builds = rt.state.shape.builds();

    // At 50% the size 8 is 4 pixels: drawn. Nothing is built for the zoom.
    zoom_to(&mut rt, 0.5);
    assert!(has(&rt, "text-small") && has(&rt, "text-large"));
    assert_eq!(rt.state.shape.builds(), builds, "no size was crossed");

    // At 30% the size 8 is 2.4 pixels: it goes; the size 16, at 4.8, stays.
    zoom_to(&mut rt, 0.3);
    assert!(!has(&rt, "text-small"), "a text of 2.4 pixels is not drawn");
    assert!(has(&rt, "text-large"));
    assert_eq!(rt.state.shape.builds(), builds + 1, "built again once");

    // Between two sizes and in a pan nothing is built: the camera is a transform of the held scene.
    zoom_to(&mut rt, 0.25);
    act(
        &mut rt,
        vec![Action::Camera {
            op: CameraOp::Pan { dx: 40.0, dy: 7.0 },
        }],
    );
    assert!(!has(&rt, "text-small") && has(&rt, "text-large"));
    assert_eq!(rt.state.shape.builds(), builds + 1, "no size was crossed");

    // At 10% the size 16 is 1.6 pixels: it goes as well, and the flat shapes stay.
    zoom_to(&mut rt, 0.1);
    assert!(!has(&rt, "text-small") && !has(&rt, "text-large"));
    assert_eq!(rt.state.shape.builds(), builds + 2);

    // Back to 100%: both are drawn again.
    zoom_to(&mut rt, 1.0);
    assert!(has(&rt, "text-small") && has(&rt, "text-large"));
}

#[test]
fn a_scene_with_no_text_is_not_built_again_for_any_zoom() {
    let nodes = include_str!("scenes/text_lod_plain.json");
    let mut rt = runtime(mini(nodes, Rc::new(LoadedAssets::default())));
    let builds = rt.state.shape.builds();
    for zoom in [0.05, 0.3, 1.0, 4.0, 0.02] {
        zoom_to(&mut rt, zoom);
    }
    assert_eq!(rt.state.shape.builds(), builds);
}
