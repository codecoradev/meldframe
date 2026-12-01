//! When a clip cuts something. A frame that clips is an element (so Rune cuts what is in it) only when something in it reaches
//! outside the frame's rounded rectangle; where nothing does the shape stays flat. Two rules decide it (`tree::sticks_out`) and
//! each has a box of `scenes/cuts.json`: a child that is inside the frame's rectangle but outside the arc of a rounded corner,
//! and a child whose rectangle is inside the frame but whose shadow or border reaches out of it (`PaintBounds`). The element tree
//! says which frames are elements and the pixels (SwiftShader's, probes away from edges, a tolerance of 8) say that the part
//! outside is cut.

use canvas_ui_rune::LoadedAssets;
use rune::{ElementInfo, Runtime};
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, mini, near, render, runtime, software_adapter};

const CUTS: &str = include_str!("scenes/cuts.json");
const WHITE: [u8; 3] = [255, 255, 255];
const GREEN: [u8; 3] = [0, 128, 0];
const RED: [u8; 3] = [255, 0, 0];
const GREY: [u8; 3] = [200, 200, 200];

fn cuts() -> Runtime<Mini> {
    runtime(mini(CUTS, Rc::new(LoadedAssets::default())))
}

fn element(rt: &Runtime<Mini>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

#[test]
fn a_child_in_the_rectangle_but_outside_the_arc_of_a_rounded_frame_makes_the_clip_an_element() {
    // `rk` is at the frame's corner: inside its rectangle (so a rectangle test would say nothing sticks out) and outside the
    // quarter circle of its radius of 30.
    let rt = cuts();
    let rc =
        element(&rt, "box-rc").expect("the frame is an element, since its corner cuts the child");
    assert!(rc.clips);
    assert!(
        (rc.radius - 30.0).abs() < 1e-4,
        "at its radius: {}",
        rc.radius
    );
}

#[test]
fn a_child_whose_shadow_or_border_reaches_out_of_the_frame_makes_the_clip_an_element() {
    let rt = cuts();
    for frame in ["cs", "cb"] {
        let e = element(&rt, &format!("box-{frame}"))
            .unwrap_or_else(|| panic!("{frame} clips what its child paints beyond its rectangle"));
        assert!(e.clips, "{frame}");
    }
}

#[track_caller]
fn expect(p: &common::Pixels, what: &str, (x, y): (u32, u32), want: [u8; 3]) {
    let got = p.at(x, y);
    assert!(
        near(got, want, 8),
        "{what} at ({x}, {y}) is {got:?}, expected {want:?}"
    );
}

#[test]
fn the_corner_the_shadow_and_the_border_of_a_child_are_cut_at_the_frame() {
    if !software_adapter() {
        return;
    }
    let p = render(mini(CUTS, Rc::new(LoadedAssets::default())), "cuts");
    // rc: the child (green, 50 by 50 at the corner of the frame at 20, 20) shows where the arc of radius 30 holds it and not in
    // the corner outside the arc, where the page shows (the frame's own fill is cut to the arc too).
    expect(&p, "the child well inside the arc", (60, 60), GREEN);
    expect(
        &p,
        "the child's corner outside the arc is cut",
        (25, 25),
        WHITE,
    );
    // cs: the child's red shadow, moved by 40 to the right of a child that is inside the frame (at 150, 20, 60 wide): it shows
    // inside the frame and is cut at the frame's edge.
    expect(&p, "the shadow inside the frame", (205, 50), RED);
    expect(&p, "the shadow beyond the frame is cut", (225, 50), WHITE);
    expect(&p, "the frame's own fill", (155, 75), GREY);
    // cb: the child at the corner of the frame (at 280, 20) has a blue border outside it, 8 wide, which lies beyond the frame
    // on the left and is cut there.
    expect(&p, "the child inside the frame", (300, 40), GREEN);
    expect(&p, "the border beyond the frame is cut", (276, 40), WHITE);
}
