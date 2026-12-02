//! The boxes that need elements of their own (a gradient, an image, shadows, a clip that cuts), on the real `Runtime` with no
//! window and no GPU: which elements there are, where they sit (read against the app layer's own rectangles, no number typed in
//! beside them), in what order, what a camera change and an arriving image rebuild, and the states of an image asset. What a
//! gradient or an image looks like is a pixel question (`rich_pixels.rs`).

use canvas_ui_rune::{Assets, LoadedAssets};
use meldframe_app::{CameraOp, Point, ZoomCommand};
use meldframe_camera::rect_to_screen;
use rune::{ElementInfo, Runtime};
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, act, mini, runtime};

const RICH: &str = include_str!("scenes/rich.json");
/// The two assets of the scene: a 4 by 2 image that arrives, and one that does not.
const WIDE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn rich(assets: &Rc<LoadedAssets>) -> Runtime<Mini> {
    runtime(mini(RICH, assets.clone()))
}

fn element(rt: &Runtime<Mini>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

fn keys(rt: &Runtime<Mini>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.key).collect()
}

fn index(keys: &[String], key: &str) -> usize {
    keys.iter()
        .position(|k| k == key)
        .unwrap_or_else(|| panic!("no element keyed {key}: {keys:?}"))
}

/// Rects of the canvas elements are in the window, which is the canvas (the window holds nothing else).
fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

fn world_on_screen(rt: &Runtime<Mini>, id: &str) -> [f32; 4] {
    let app = &rt.state.app;
    let r = rect_to_screen(
        &app.state().camera,
        &app.world_rect(id).expect("in the scene"),
    );
    [r.x as f32, r.y as f32, r.w as f32, r.h as f32]
}

#[test]
fn a_clip_that_cuts_nothing_is_not_an_element_and_a_scene_of_such_boxes_is_one_shape() {
    // `card` clips (a frame does by default) and has a child inside it, but nothing sticks out, so a clip would cut nothing.
    let rt = rich(&Rc::new(LoadedAssets::default()));
    assert!(element(&rt, "box-card").is_none());
    // The scene of only the plain boxes of the file is the single shape element it always was.
    let all: Vec<serde_json::Value> = serde_json::from_str(RICH).expect("the scene parses");
    let plain: Vec<_> = all
        .into_iter()
        .filter(|n| ["page", "card", "dot"].contains(&n["id"].as_str().unwrap_or_default()))
        .collect();
    let nodes = serde_json::to_string(&plain).expect("json");
    let rt = runtime(mini(&nodes, Rc::new(LoadedAssets::default())));
    let keys = keys(&rt);
    assert!(keys.contains(&"canvas".to_string()));
    assert!(
        !keys
            .iter()
            .any(|k| k.starts_with("box-") || k.starts_with("run-") || k.starts_with("shadow-")),
        "a flat scene has no element of its own for a box: {keys:?}"
    );
}

#[test]
fn a_clip_that_cuts_is_an_element_and_what_it_cuts_is_drawn_inside_it() {
    let rt = rich(&Rc::new(LoadedAssets::default()));
    let c = element(&rt, "box-c").expect("the clipping frame has an element");
    assert!(c.clips, "it clips what is in it");
    assert!(
        (c.radius - 10.0).abs() < 1e-4,
        "at its corner radius: {}",
        c.radius
    );
    assert!(
        near(c.rect, world_on_screen(&rt, "c")),
        "at the app layer's rectangle: {:?}",
        c.rect
    );
    // The box `k` of the frame is not an element of its own: it is drawn in a shape that is a child of the frame's element.
    assert!(element(&rt, "box-k").is_none());
    let all = rt.elements();
    let at = all
        .iter()
        .position(|e| e.key.as_deref() == Some("box-c"))
        .unwrap();
    let inside: Vec<&ElementInfo> = all.iter().filter(|e| e.parent == Some(at)).collect();
    assert_eq!(
        inside.len(),
        1,
        "one shape in the frame: {:?}",
        inside.iter().map(|e| &e.key).collect::<Vec<_>>()
    );
    assert!(
        inside[0]
            .key
            .as_deref()
            .is_some_and(|k| k.starts_with("run-"))
    );
    // A frame that has a child but cuts nothing is not an element (above), and `page` clips nothing here: `clip` is off.
    assert!(element(&rt, "box-page").is_none());
}

#[test]
fn the_shadows_of_a_clipping_frame_are_not_inside_its_clip() {
    let rt = rich(&Rc::new(LoadedAssets::default()));
    let all = rt.elements();
    let (shadow, body) = (index(&keys(&rt), "shadow-c"), index(&keys(&rt), "box-c"));
    assert!(shadow < body, "the shadows are behind the box");
    let shadow = element(&rt, "shadow-c").unwrap();
    let body = all
        .iter()
        .position(|e| e.key.as_deref() == Some("box-c"))
        .unwrap();
    assert_ne!(
        shadow.parent,
        Some(body),
        "a shadow inside the clip would be cut by it"
    );
    assert!(!shadow.clips);
}

#[test]
fn the_elements_come_in_the_paint_order_of_the_file() {
    let rt = rich(&Rc::new(LoadedAssets::default()));
    let keys = keys(&rt);
    // Scene order: the page, g, g0, go, s, s2, c (with k), ix, ic, in, if, rg. Elements of boxes that have one keep it.
    let order = [
        "box-g",
        "box-g0",
        "box-go",
        "shadow-s",
        "shadow-s2",
        "shadow-c",
        "box-c",
        "box-rg",
    ];
    let at: Vec<usize> = order.iter().map(|k| index(&keys, k)).collect();
    assert!(
        at.windows(2).all(|w| w[0] < w[1]),
        "{order:?} are at {at:?} in {keys:?}"
    );
    // The page's fill is behind all of them, in the first shape.
    assert!(index(&keys, "run-1") < index(&keys, "box-g"));
}

#[test]
fn a_pan_a_zoom_and_a_pinch_rebuild_nothing_and_move_each_element_where_the_app_layer_puts_its_box()
{
    let assets = Rc::new(LoadedAssets::default());
    let mut rt = rich(&assets);
    let (builds, epoch) = (rt.state.shape.builds(), rt.state.app.scene_epoch());
    for op in [
        CameraOp::Pan { dx: 30.0, dy: 20.0 },
        CameraOp::Zoom {
            command: ZoomCommand::In,
        },
        CameraOp::ZoomAt {
            factor: 1.5,
            at: Point { x: 120.0, y: 90.0 },
        },
    ] {
        act(&mut rt, vec![meldframe_app::Action::Camera { op }]);
        let zoom = rt.state.app.state().camera.zoom as f32;
        for id in ["g", "go", "rg"] {
            let e = element(&rt, &format!("box-{id}")).unwrap();
            assert!(
                near(e.rect, world_on_screen(&rt, id)),
                "box-{id} after the camera moved: {:?}",
                e.rect
            );
        }
        let g = element(&rt, "box-g").unwrap();
        assert!(
            (g.scale - zoom).abs() < 1e-6,
            "drawn at the zoom of the camera"
        );
    }
    assert_eq!(
        rt.state.shape.builds(),
        builds,
        "no element was built again"
    );
    assert_eq!(rt.state.app.scene_epoch(), epoch);
}

#[test]
fn an_image_that_is_not_ready_draws_no_image_and_one_that_arrives_is_built_in_once() {
    let assets = Rc::new(LoadedAssets::default());
    let mut rt = rich(&assets);
    assert!(
        element(&rt, "image-ic").is_none(),
        "an image that has not arrived draws its fill"
    );
    assert!(element(&rt, "box-ic").is_none());
    assert_eq!(rt.state.shape.builds(), 1);
    // The scene asked for the two assets of its image fills, once each.
    let mut wanted = assets.take_wanted();
    wanted.sort();
    assert_eq!(wanted, [WIDE, BAD]);
    assert!(assets.take_wanted().is_empty(), "each is asked for once");

    // The wide image arrives: 4 by 2 pixels. The scene is built once more, with the three boxes that use it as elements.
    assets.ready(
        WIDE,
        4,
        2,
        [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 0, 255],
        ]
        .repeat(2)
        .concat(),
    );
    act(&mut rt, vec![]);
    assert_eq!(rt.state.shape.builds(), 2);
    for id in ["ic", "in", "if"] {
        let body =
            element(&rt, &format!("box-{id}")).unwrap_or_else(|| panic!("no element for {id}"));
        assert!(near(body.rect, world_on_screen(&rt, id)));
        assert!(body.clips, "the image is cut at the box's rounded corners");
        assert!(element(&rt, &format!("image-{id}")).is_some());
    }
    // Another frame with nothing new builds nothing.
    act(&mut rt, vec![]);
    assert_eq!(rt.state.shape.builds(), 2);
}

#[test]
fn a_missing_and_a_failed_asset_draw_the_fill_and_are_reported_with_their_codes() {
    let assets = Rc::new(LoadedAssets::default());
    let mut rt = rich(&assets);
    assets.missing(BAD, "asset_not_found");
    assets.failed(WIDE, "asset_unreadable");
    act(&mut rt, vec![]);
    assert_eq!(
        rt.state.shape.builds(),
        2,
        "a settled asset is a change of the scene"
    );
    assert!(
        !keys(&rt).iter().any(|k| k.starts_with("image-")),
        "no image is drawn"
    );
    assert_eq!(
        assets.problems(),
        [
            (WIDE.to_string(), "asset_unreadable".to_string()),
            (BAD.to_string(), "asset_not_found".to_string())
        ]
    );
    // The state is the asset's, not the file's: asking again changes nothing.
    assert!(matches!(
        assets.state(BAD),
        canvas_ui_rune::AssetState::Missing(_)
    ));
}
