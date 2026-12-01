//! What a gradient, a shadow, a clip and an image fill look like, read from the pixels Rune draws headless on SwiftShader's
//! Vulkan (a software adapter: the pixels are its, and the tests print SKIPPED where `VK_ICD_FILENAMES` does not name it).
//! Each probe is a point of the scene in `scenes/rich.json` whose colour follows from the model alone: the CSS gradient line
//! (`web-paint/gradient.ts`), the fit of an image (`web-paint/image.ts`), the order of shadows (the first is the bottom) and the
//! cut of a clip. They are probes, not images: they say nothing about the pixels between them or at an edge (anti-aliasing).
//! The tolerance is 8 per channel, tighter than the 40/255 of the contract's solid paint probes (C3), because the points are
//! far from any edge and, in an image, at the middle of a column (a stretched 4 pixel image is filtered between columns).

use canvas_ui_rune::LoadedAssets;
use meldframe_app::{Action, CameraOp, Point};
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, mini, near, render, software_adapter};

const RICH: &str = include_str!("scenes/rich.json");
const WIDE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const WHITE: [u8; 3] = [255, 255, 255];
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const YELLOW: [u8; 3] = [255, 255, 0];
const MAGENTA: [u8; 3] = [255, 0, 255];
const TOLERANCE: u8 = 8;

/// A 4 by 2 image: four columns, red, green, blue and yellow, the two rows the same.
fn wide(assets: &LoadedAssets) {
    let row: Vec<u8> = [RED, GREEN, BLUE, YELLOW]
        .iter()
        .flat_map(|c| [c[0], c[1], c[2], 255])
        .collect();
    assets.ready(WIDE, 4, 2, [row.clone(), row].concat());
}

#[track_caller]
fn expect(pixels: &common::Pixels, what: &str, (x, y): (u32, u32), want: [u8; 3]) {
    let got = pixels.at(x, y);
    assert!(
        near(got, want, TOLERANCE),
        "{what} at ({x}, {y}) is {got:?}, expected {want:?}"
    );
}

fn scene_with(assets: Rc<LoadedAssets>, camera: Option<CameraOp>) -> impl Fn() -> Mini {
    let make = mini(RICH, assets);
    move || {
        let mut state = make();
        if let Some(op) = &camera {
            state.app.dispatch(Action::Camera { op: op.clone() });
        }
        state
    }
}

#[test]
fn gradients_follow_the_css_line_in_srgb_and_fade_with_the_box() {
    if !software_adapter() {
        return;
    }
    let p = render(
        scene_with(Rc::new(LoadedAssets::default()), None),
        "gradients",
    );
    // g: black to white at 90 degrees across 100 points from x = 10 (left to right).
    expect(
        &p,
        "left end of the 90 degree gradient",
        (11, 20),
        [3, 3, 3],
    );
    expect(&p, "its middle", (60, 20), [128, 128, 128]);
    expect(
        &p,
        "right end of the 90 degree gradient",
        (108, 20),
        [252, 252, 252],
    );
    // g0: at 0 degrees the first colour is at the bottom, the last at the top (CSS: 0 points up).
    expect(
        &p,
        "top of the 0 degree gradient",
        (60, 40),
        [249, 249, 249],
    );
    expect(&p, "bottom of the 0 degree gradient", (60, 59), [6, 6, 6]);
    // go: the same gradient at an opacity of one half over the white page: the middle is half way from grey to white.
    expect(
        &p,
        "the middle of the faded gradient",
        (60, 80),
        [191, 191, 191],
    );
    // The fill under a gradient shows only where the gradient is transparent: g has a red fill and no red shows (above); `go`,
    // `g0` and `rg` have no fill, since a node with none takes the default one.
    // rg: the radial gradient is the first stop at the centre and the last at the farthest corner (80 by 80 at 280, 200).
    expect(&p, "the centre of the radial gradient", (320, 240), RED);
    // The radius reaches the farthest corner, hypot(40, 40) = 56.6, so the middle of the right edge, 39.5 from the centre, is
    // 70 percent of the way from red to blue, not at the end.
    expect(
        &p,
        "the middle of the right edge of the radial gradient",
        (359, 240),
        [77, 0, 178],
    );
    expect(
        &p,
        "the farthest corner is the last stop",
        (281, 201),
        [10, 0, 245],
    );
}

#[test]
fn shadows_are_behind_in_the_model_order_and_a_clip_does_not_cut_its_own_shadow() {
    if !software_adapter() {
        return;
    }
    let p = render(
        scene_with(Rc::new(LoadedAssets::default()), None),
        "shadows",
    );
    // s: a white 40 by 40 box at 150, 10 with a red hard shadow moved by 10, 10.
    expect(&p, "the shadow beyond the box", (195, 55), RED);
    expect(&p, "the box over its shadow", (170, 30), WHITE);
    expect(&p, "the page beside the shadow", (205, 30), WHITE);
    // s2: two shadows, red (the first, so the bottom) moved by 10 and blue moved by 5: blue is over red where they meet.
    expect(&p, "where blue lies over red", (272, 52), BLUE);
    expect(&p, "red alone", (278, 58), RED);
    // c: a frame that clips, with a child that sticks out and a red shadow moved by 60, 0. The child is cut at the frame's
    // rectangle and its rounded corner, and the shadow lies outside the clip and is not cut by it.
    expect(&p, "the child inside the frame", (55, 140), [0, 128, 0]);
    expect(&p, "the child outside the frame is cut", (80, 180), WHITE);
    expect(&p, "the shadow of the clipping frame", (90, 115), RED);
    expect(
        &p,
        "the rounded corner of the frame shows the page",
        (10, 110),
        WHITE,
    );
    // The frame's border lies on its edge (centred, 4 wide): over the child it clips, and past the clip, which does not cut it.
    expect(
        &p,
        "the border over the child, inside the edge",
        (58, 140),
        BLUE,
    );
    expect(
        &p,
        "the border past the clip, outside the edge",
        (61, 140),
        BLUE,
    );
}

/// A known gap, written as what is drawn today so that it is seen when it changes (as `known-gaps.mjs` of the oracle does):
/// the web canvas cuts the box out of its own shadow, so a box with a translucent fill shows the page through it, and Rune's
/// shadow is drawn behind the whole element and shows through.
#[test]
fn known_gap_a_translucent_box_shows_its_shadow_through_where_the_web_canvas_shows_the_page() {
    if !software_adapter() {
        return;
    }
    let p = render(
        scene_with(Rc::new(LoadedAssets::default()), None),
        "translucent",
    );
    // tr: a box with a fill of alpha 0 at 300, 10, 40 by 40, a red hard shadow moved by 10, 10. (330, 40) is inside the box and
    // inside the shadow: the web canvas draws the page's white there.
    expect(
        &p,
        "inside the box and the shadow (the web canvas: white)",
        (330, 40),
        RED,
    );
    expect(&p, "inside the shadow only", (345, 55), RED);
    expect(&p, "inside the box only", (305, 15), WHITE);
}

/// A known gap, in the same way: the web canvas draws the border of a box over its children (`stage.ts`), and here the border of
/// a box that has no element of its own is part of the flat shape, drawn right after the box's fill and so before its children,
/// which cover it. (A box with an element has its border drawn over what it clips: `rich_pixels` above.)
#[test]
fn known_gap_the_border_of_a_plain_box_is_under_its_children_where_the_web_canvas_draws_it_over_them()
 {
    if !software_adapter() {
        return;
    }
    // A frame that cuts nothing (the child is inside it) with a blue border, 8 wide, inside; a green child over its corner.
    let nodes = r##"[
      {"id": "page", "type": "frame", "x": 0, "y": 0, "w": 400, "h": 300, "fill": "#ffffff", "clip": false},
      {"id": "bf", "type": "frame", "parentId": "page", "x": 20, "y": 20, "w": 100, "h": 100, "fill": "#c8c8c8", "clip": true,
       "border": {"width": 8, "color": "#0000ff", "position": "inside"}},
      {"id": "bc", "type": "rect", "parentId": "bf", "x": 0, "y": 0, "w": 40, "h": 40, "fill": "#008000"}
    ]"##;
    let p = render(
        mini(nodes, Rc::new(LoadedAssets::default())),
        "border-order",
    );
    expect(&p, "the border where no child is", (24, 100), BLUE);
    expect(&p, "the child inside the border", (45, 45), [0, 128, 0]);
    // On the child's side of the frame: the web canvas shows the border (blue) over the child; here the child covers it.
    expect(
        &p,
        "the border under the child (the web canvas: blue)",
        (24, 40),
        [0, 128, 0],
    );
}

#[test]
fn an_image_is_drawn_for_each_fit_and_the_fill_shows_where_it_does_not_reach() {
    if !software_adapter() {
        return;
    }
    let assets = Rc::new(LoadedAssets::default());
    // Before it arrives, and for an asset the server does not have, a box draws its fill.
    let before = render(scene_with(assets.clone(), None), "images-before");
    expect(&before, "an image that has not arrived", (40, 230), MAGENTA);
    expect(
        &before,
        "the same, for the fit that letterboxes",
        (130, 230),
        MAGENTA,
    );
    wide(&assets);
    assets.missing(BAD, "asset_not_found");
    let p = render(scene_with(assets, None), "images");
    // cover (the box is 60 by 60 at 10, 200): the 4 by 2 image is scaled to the height and cut at the sides, so the two middle
    // columns show, green on the left half and blue on the right.
    expect(&p, "cover, left half", (25, 205), GREEN);
    expect(&p, "cover, right half", (55, 255), BLUE);
    // contain (at 100, 200): all four columns of 15 points in a strip 30 high, centred; the fill is above and below it.
    expect(&p, "contain, first column", (107, 230), RED);
    expect(&p, "contain, last column", (152, 230), YELLOW);
    expect(&p, "contain, the fill above the image", (130, 205), MAGENTA);
    expect(&p, "contain, the fill below the image", (130, 255), MAGENTA);
    // fill (at 190, 200): stretched, each column 15 points wide over the whole height.
    expect(&p, "fill, first column", (197, 205), RED);
    expect(&p, "fill, second column", (212, 255), GREEN);
    expect(&p, "fill, third column", (227, 205), BLUE);
    expect(&p, "fill, last column", (242, 255), YELLOW);
    // ix: the asset is missing, so the box shows its fill.
    expect(&p, "a missing asset", (310, 140), MAGENTA);
}

#[test]
fn the_camera_scales_and_moves_the_gradients_the_clip_and_the_images_with_the_scene() {
    if !software_adapter() {
        return;
    }
    let assets = Rc::new(LoadedAssets::default());
    wide(&assets);
    // Zoom 2 about the top left corner of the canvas: a world point (x, y) is at (2x, 2y).
    let at = Point { x: 0.0, y: 0.0 };
    let p = render(
        scene_with(assets, Some(CameraOp::ZoomAt { factor: 2.0, at })),
        "zoomed",
    );
    expect(
        &p,
        "the middle of the gradient, world (60, 20)",
        (120, 40),
        [128, 128, 128],
    );
    // The clip is cut at the frame's rectangle, world (60, y), which is now x = 120.
    expect(&p, "the child inside the frame", (115, 280), [0, 128, 0]);
    expect(&p, "the child outside the frame", (125, 280), WHITE);
    // The cover image at world (10, 200) is now at (20, 400): below this 300 high window, so look at the contain-free gradient
    // and the shadow instead: the shadow of s is at world 160..200, now 320..400, partly out of the window.
    expect(&p, "the shadow beyond the box", (390, 110), RED);
}
