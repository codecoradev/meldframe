//! What the texts of a scene look like, read from the pixels Rune draws headless on SwiftShader's Vulkan (a software adapter: the
//! pixels are its, and the tests print SKIPPED where `VK_ICD_FILENAMES` does not name it). The scene is `scenes/text.json`: texts on a
//! white page. A probe counts the pixels of a box that are not the page, so it says where ink is and how much, never what a glyph
//! looks like.

use canvas_ui_rune::LoadedAssets;
use meldframe_app::{Action, CameraOp, Point};
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, mini, near, render, software_adapter};

const TEXT: &str = include_str!("scenes/text.json");
const WHITE: [u8; 3] = [255, 255, 255];

fn scene(camera: Option<CameraOp>) -> impl Fn() -> Mini {
    let make = mini(TEXT, Rc::new(LoadedAssets::default()));
    move || {
        let mut state = make();
        if let Some(op) = &camera {
            state.app.dispatch(Action::Camera { op: op.clone() });
        }
        state
    }
}

/// The pixels of the box `[x0, y0, x1, y1)` that are further than 24 per channel from `background`, and the darkest of them.
fn ink(p: &common::Pixels, [x0, y0, x1, y1]: [u32; 4], background: [u8; 3]) -> (u32, u32) {
    let (mut count, mut darkest) = (0, 765);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = p.at(x, y);
            if !near(c, background, 24) {
                count += 1;
                darkest = darkest.min(u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2]));
            }
        }
    }
    (count, darkest)
}

#[test]
fn a_text_is_glyphs_in_its_ink_and_not_a_block_of_it() {
    if !software_adapter() {
        return;
    }
    let p = render(scene(None), "glyphs");
    // title: 20 point bold, #112233, in a 160 by 24 box at (10, 10).
    let (count, darkest) = ink(&p, [10, 10, 170, 34], WHITE);
    let area = 160 * 24;
    assert!(count > 150, "glyphs have ink: {count}");
    assert!(
        count < area * 6 / 10,
        "glyphs are not the whole box ({count} of {area}): the fill must not be painted as a rectangle"
    );
    assert!(
        darkest < 3 * 90,
        "the ink is the dark fill of the node: {darkest}"
    );
}

#[test]
fn the_alignment_puts_the_ink_where_the_node_says() {
    if !software_adapter() {
        return;
    }
    let p = render(scene(None), "align");
    // mid: centred in x 10..210; end: right aligned in the same width.
    let (left_mid, _) = ink(&p, [10, 50, 40, 70], WHITE);
    let (centre_mid, _) = ink(&p, [85, 50, 135, 70], WHITE);
    assert_eq!(left_mid, 0, "centred text leaves the left edge empty");
    assert!(centre_mid > 20, "and has ink in the middle: {centre_mid}");
    let (left_end, _) = ink(&p, [10, 80, 150, 100], WHITE);
    let (right_end, _) = ink(&p, [170, 80, 210, 100], WHITE);
    assert_eq!(left_end, 0, "right aligned text leaves the left side empty");
    assert!(right_end > 20, "and has ink at the right edge: {right_end}");
}

#[test]
fn a_long_text_wraps_inside_its_box_and_a_multi_line_text_has_each_line() {
    if !software_adapter() {
        return;
    }
    let p = render(scene(None), "wrap");
    // wrap: 14 point text in an 80 point wide box at (220, 10): three or more lines, none beyond x = 300 (the glyphs may
    // overhang the box by a pixel).
    let (inside, _) = ink(&p, [220, 10, 301, 90], WHITE);
    let (beyond, _) = ink(&p, [303, 10, 400, 90], WHITE);
    assert!(inside > 200, "wrapped text has ink: {inside}");
    assert_eq!(beyond, 0, "no line runs past the box");
    let rows: Vec<u32> = (10..90)
        .filter(|&y| ink(&p, [220, y, 301, y + 1], WHITE).0 > 0)
        .collect();
    let bands = rows.windows(2).filter(|w| w[1] - w[0] > 1).count() + 1;
    assert!(bands >= 3, "three lines or more: {bands} bands in {rows:?}");
    // lines: "one", "two", "three" at 14 points, three bands of rows.
    let rows: Vec<u32> = (110..170)
        .filter(|&y| ink(&p, [10, y, 110, y + 1], WHITE).0 > 0)
        .collect();
    let bands = rows.windows(2).filter(|w| w[1] - w[0] > 1).count() + 1;
    assert_eq!(bands, 3, "three lines: {rows:?}");
}

#[test]
fn the_alpha_the_opacity_and_a_clip_are_in_the_pixels() {
    if !software_adapter() {
        return;
    }
    let p = render(scene(None), "faded");
    // half ink is #ff000080 on white: the darkest red channel stays high, green and blue are about half.
    let mut found = false;
    for y in 110..130 {
        for x in 220..320 {
            let c = p.at(x, y);
            if c[0] > 240 && (100..200).contains(&c[1]) && (100..200).contains(&c[2]) {
                found = true;
            }
        }
    }
    assert!(found, "a pixel of half red on white");
    // The faded text sits on a frame that is at half opacity: lighter than black text at full opacity (title).
    let (_, faint) = ink(&p, [224, 204, 324, 224], [247, 247, 247]);
    assert!(
        faint > 3 * 110,
        "quarter ink is light grey at its darkest: {faint}"
    );
    // cut: the frame is 60 wide from x = 220; its text is 200 wide and would reach x = 420 if nothing cut it.
    let (inside, _) = ink(&p, [224, 254, 280, 272], [221, 221, 221]);
    let (outside, _) = ink(&p, [281, 254, 400, 272], WHITE);
    assert!(inside > 30, "the part inside the frame is drawn: {inside}");
    assert_eq!(outside, 0, "and the part outside it is cut");
}

#[test]
fn a_zoomed_text_is_drawn_larger_and_sharp() {
    if !software_adapter() {
        return;
    }
    let one = render(scene(None), "zoom1");
    let (small, _) = ink(&one, [10, 10, 170, 34], WHITE);
    let zoom = CameraOp::ZoomAt {
        factor: 2.0,
        at: Point { x: 0.0, y: 0.0 },
    };
    let two = render(scene(Some(zoom)), "zoom2");
    let (large, _) = ink(&two, [20, 20, 340, 68], WHITE);
    // Twice the size is four times the ink (a bitmap scaled up would be the same ink, blurred).
    assert!(
        large > small * 3,
        "the glyphs are drawn at twice the size: {small} then {large}"
    );
}
