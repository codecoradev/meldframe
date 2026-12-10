//! The text nodes of a scene, on the real `Runtime` with no window and no GPU: each text node is a text element of its own at
//! the app layer's rectangle, with its words, size, weight, colour and alignment, and none of them is a filled block. What the
//! glyphs look like is a pixel question (`text_pixels.rs`).

use canvas_ui_rune::LoadedAssets;
use meldframe_app::{CameraOp, Point, ZoomCommand};
use meldframe_camera::rect_to_screen;
use rune::shape::Op;
use rune::{ElementInfo, Runtime};
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, act, fill_of, mini, runtime};

const TEXT: &str = include_str!("scenes/text.json");

fn texts() -> Runtime<Mini> {
    runtime(mini(TEXT, Rc::new(LoadedAssets::default())))
}

fn element(rt: &Runtime<Mini>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

fn text_of(rt: &Runtime<Mini>, id: &str) -> ElementInfo {
    element(rt, &format!("text-{id}")).unwrap_or_else(|| panic!("no text element for {id}"))
}

fn world_on_screen(rt: &Runtime<Mini>, id: &str) -> [f32; 4] {
    let app = &rt.state.app;
    let r = rect_to_screen(
        &app.state().camera,
        &app.world_rect(id).expect("in the scene"),
    );
    [r.x as f32, r.y as f32, r.w as f32, r.h as f32]
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn each_text_node_is_a_text_element_at_its_rectangle_with_its_words_size_and_weight() {
    let rt = texts();
    let title = text_of(&rt, "title");
    assert_eq!(title.role, "text");
    assert_eq!(title.text.as_deref(), Some("Hello canvas"));
    assert!(
        near(title.rect, world_on_screen(&rt, "title")),
        "{:?}",
        title.rect
    );
    let style = title.text_style.expect("a text has a style");
    assert_eq!((style.size, style.weight), (20.0, 700.0));
    // The colour is the node's fill, which is the ink of a text.
    let ink = title.text_color.expect("a text has a colour");
    assert_eq!(ink.hex()[..7].to_lowercase(), fill_of(TEXT, "title"));
    assert!((ink.a - 1.0).abs() < 1e-4);
}

#[test]
fn a_text_node_is_not_also_a_filled_block_of_its_ink() {
    // The fill of a text is its ink: a flat shape that painted it as a rectangle would hide the glyphs under a solid block.
    let rt = texts();
    let boxes = rt.state.app.scene();
    let filled: Vec<usize> = canvas_ui_rune::paint(&boxes)
        .ops
        .iter()
        .enumerate()
        .filter(|(_, op)| matches!(op, Op::Fill { .. } | Op::FillCompound { .. }))
        .map(|(i, _)| i)
        .collect();
    // The page, the faded frame and the frame that clips are the only boxes of the file with a fill that is a fill.
    assert_eq!(
        filled.len(),
        3,
        "only the three frames are blocks: {filled:?}"
    );
    assert!(
        element(&rt, "box-title").is_none(),
        "a text has no body element"
    );
}

#[test]
fn the_line_height_is_the_whole_pixel_the_layout_measured_and_the_text_wraps_at_the_box() {
    let rt = texts();
    let wrap = text_of(&rt, "wrap");
    assert!(wrap.wrap, "a text wraps at the width of its box");
    let style = wrap.text_style.expect("a style");
    assert_eq!(style.line_height.fract(), 0.0, "a whole pixel: {style:?}");
    assert!(style.line_height >= 14.0);
    let [w, h] = wrap.text_size.expect("laid out");
    assert!(w <= 80.5, "wrapped inside its 80 point box: {w}");
    assert!(
        h >= 3.0 * style.line_height - 0.01,
        "three lines or more: {h}"
    );
    // The lines the app layer's own measurer gives the same box are as many as the ones drawn.
    let lines = text_of(&rt, "lines").text_size.expect("laid out");
    let lh = text_of(&rt, "lines").text_style.expect("style").line_height;
    assert!(
        (lines[1] - 3.0 * lh).abs() < 0.01,
        "three lines of {lh}: {lines:?}"
    );
}

#[test]
fn the_lines_drawn_are_the_lines_the_layout_measured_for_the_same_box() {
    // One measurer sizes a hug text and one style draws it: the height Rune lays the drawn text out at is the height the layout's
    // measurer answers for the node at the width of its box, so a box sized from a measurement holds the lines drawn in it.
    let rt = texts();
    let measurer = meldframe_text_rune::RuneMeasurer::bundled_fonts_only();
    let nodes: Vec<meldframe_protocol::Node> = serde_json::from_str(TEXT).expect("nodes");
    for id in ["title", "mid", "lines", "wrap", "half"] {
        let node = nodes.iter().find(|n| n.id == id).expect("node");
        let (_, want) = measurer.exact(node, Some(node.w));
        let got = text_of(&rt, id).text_size.expect("laid out")[1];
        assert!(
            (f64::from(got) - want).abs() < 0.01,
            "{id}: drawn {got}, measured {want}"
        );
    }
}

#[test]
fn the_alignment_is_the_nodes_and_the_alpha_of_its_colour_is_kept() {
    let rt = texts();
    let mid = text_of(&rt, "mid");
    let end = text_of(&rt, "end");
    // The element is the box; the lines sit inside it by the alignment, which Rune lays out.
    assert!(near(mid.rect, world_on_screen(&rt, "mid")));
    assert!(near(end.rect, world_on_screen(&rt, "end")));
    let half = text_of(&rt, "half").text_color.expect("colour");
    assert!((half.a - 128.0 / 255.0).abs() < 0.01, "{half:?}");
    // No fill at all is black, as the web canvas draws it (`fill ?? 0`).
    let bare = text_of(&rt, "bare").text_color.expect("colour");
    assert_eq!(
        bare.hex()[..7].to_lowercase(),
        fill_of(TEXT, "lines"),
        "the node with no fill is drawn in the colour of the node written black"
    );
}

#[test]
fn an_empty_text_draws_nothing_and_a_hostile_one_is_drawn_without_its_controls() {
    let rt = texts();
    assert!(element(&rt, "text-empty").is_none());
    let hostile = text_of(&rt, "hostile");
    let shown = hostile.text.expect("text");
    // The controls go; the bidi override and the zero width space are content of the node and stay inside its own element.
    assert!(
        !shown.chars().any(|c| c.is_control() && c != '\n'),
        "{shown:?}"
    );
    assert!(shown.starts_with('a') && shown.ends_with('e'), "{shown:?}");
    // Right to left text is a text like the others.
    assert_eq!(text_of(&rt, "rtl").text.as_deref(), Some("שלום עולם"));
}

#[test]
fn the_opacity_of_a_node_and_of_the_frames_above_it_multiplies_into_the_ink() {
    let rt = texts();
    let faint = text_of(&rt, "faint").text_color.expect("colour");
    assert!(
        (faint.a - 0.25).abs() < 0.01,
        "0.5 of a frame at 0.5: {faint:?}"
    );
}

#[test]
fn a_text_in_a_frame_that_clips_is_cut_with_the_frame_and_one_that_cuts_nothing_is_not() {
    let rt = texts();
    let cut = element(&rt, "box-cut").expect("the frame that cuts has an element");
    assert!(cut.clips);
    let over = text_of(&rt, "over");
    assert_eq!(over.parent, Some(index_of(&rt, "box-cut")));
    // `page` has `clip: false`: its texts are in the flat scene, not in an element that cuts.
    assert!(element(&rt, "box-page").is_none());
}

fn index_of(rt: &Runtime<Mini>, key: &str) -> usize {
    rt.elements()
        .iter()
        .position(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn a_pan_and_a_zoom_move_the_texts_and_rebuild_nothing() {
    let mut rt = texts();
    let (builds, epoch) = (rt.state.shape.builds(), rt.state.app.scene_epoch());
    let before = text_of(&rt, "title").rect;
    act(
        &mut rt,
        vec![meldframe_app::Action::Camera {
            op: CameraOp::Pan { dx: 25.0, dy: 10.0 },
        }],
    );
    let panned = text_of(&rt, "title").rect;
    assert!(
        (panned[0] - before[0] - 25.0).abs() < 0.01 && (panned[1] - before[1] - 10.0).abs() < 0.01
    );
    act(
        &mut rt,
        vec![meldframe_app::Action::Camera {
            op: CameraOp::ZoomAt {
                factor: 2.0,
                at: Point { x: 0.0, y: 0.0 },
            },
        }],
    );
    let zoomed = text_of(&rt, "title");
    assert!(near(zoomed.rect, world_on_screen(&rt, "title")));
    act(
        &mut rt,
        vec![meldframe_app::Action::Camera {
            op: CameraOp::Zoom {
                command: ZoomCommand::Reset,
            },
        }],
    );
    assert_eq!(rt.state.shape.builds(), builds, "no rebuild for a camera");
    assert_eq!(rt.state.app.scene_epoch(), epoch);
}

#[test]
fn a_changed_weight_or_size_builds_the_scene_again_once_and_shows_in_the_text() {
    let mut rt = texts();
    let builds = rt.state.shape.builds();
    act(
        &mut rt,
        vec![
            meldframe_app::Action::SetProperty {
                id: "title".into(),
                property: meldframe_app::Property::FontWeight(400),
            },
            meldframe_app::Action::SetProperty {
                id: "title".into(),
                property: meldframe_app::Property::FontSize(30.0),
            },
        ],
    );
    let style = text_of(&rt, "title").text_style.expect("style");
    assert_eq!((style.size, style.weight), (30.0, 400.0));
    assert_eq!(rt.state.shape.builds(), builds + 1);
}
