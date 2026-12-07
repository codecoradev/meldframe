//! What the canvas draws for an ellipse (E8.3.12, the pixel half of `packages/web-e2e/scripts/ellipse-e2e.mjs`): a pill, not a box. The
//! middle of each edge and the centre are the fill, the corner of the box and a point outside it are the page. The first test reads
//! the path the painter hands to Rune and runs everywhere; the second reads the pixels of Rune's headless render and needs
//! SwiftShader's Vulkan (`VK_ICD_FILENAMES`), so it prints SKIPPED where none is named. An ellipse is drawn as a rounded rectangle of
//! half its shorter side (`meldframe_render`), which is a pill when the box is not square; a true ellipse is the export's, and the
//! difference is the contract's, not asked here.

use canvas_ui_rune::{LoadedAssets, paint};
use rune::shape::Op;
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{app_of, mini, near, render, software_adapter};

const ELLIPSE: &str = include_str!("scenes/ellipse.json");
const WHITE: [u8; 3] = [255, 255, 255];
const FILL: [u8; 3] = [0x3f, 0x3f, 0x46];

/// The corner points of every filled contour of the scene, back to front.
fn contours() -> Vec<Vec<[f32; 2]>> {
    paint(&app_of(ELLIPSE).scene())
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Fill { points, .. } => Some(points.clone()),
            Op::FillCompound { contours, .. } => Some(contours.concat()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_path_of_an_ellipse_has_the_middle_of_each_edge_and_none_of_the_corner() {
    let all = contours();
    assert_eq!(all.len(), 2, "the page and the ellipse");
    let pill = &all[1];
    let near_to = |c: [f32; 2]| {
        pill.iter()
            .map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt())
            .fold(f32::MAX, f32::min)
    };
    // The box is 200 by 120 at 100, 100, so the radius is 60: the ends of the straight sides are on the path (a point of it is at
    // the middle of the left and of the right edge), and the nearest point to a corner of the box is the quarter circle's, which is
    // 0.41 of the radius away (a box would have a point on the corner).
    for (what, at) in [
        ("the middle of the left edge", [100.0, 160.0]),
        ("the middle of the right edge", [300.0, 160.0]),
    ] {
        assert!(
            near_to(at) < 0.5,
            "{what}: the path is {} away",
            near_to(at)
        );
    }
    for (what, corner) in [
        ("top left", [100.0, 100.0]),
        ("top right", [300.0, 100.0]),
        ("bottom right", [300.0, 220.0]),
        ("bottom left", [100.0, 220.0]),
    ] {
        assert!(
            near_to(corner) > 0.4 * 60.0,
            "{what} corner of the box is {} from the path: a box, not a pill",
            near_to(corner)
        );
    }
}

#[test]
fn the_canvas_draws_a_pill_the_edges_and_the_centre_are_the_fill_and_the_corners_are_the_page() {
    if !software_adapter() {
        return;
    }
    let p = render(mini(ELLIPSE, Rc::new(LoadedAssets::default())), "ellipse");
    for (what, at, want) in [
        ("centre", (200, 160), FILL),
        ("left edge", (104, 160), FILL),
        ("right edge", (296, 160), FILL),
        ("top-left corner", (104, 104), WHITE),
        ("bottom-right corner", (296, 216), WHITE),
        ("bottom-left corner", (104, 216), WHITE),
        ("outside the box", (96, 160), WHITE),
    ] {
        let got = p.at(at.0, at.1);
        assert!(
            near(got, want, 12),
            "{what} at {at:?} is {got:?}, want {want:?}"
        );
    }
}
