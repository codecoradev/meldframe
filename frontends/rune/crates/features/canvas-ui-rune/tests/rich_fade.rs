//! The opacity of a box reaches every part of it that is drawn as an element of its own: the fill of its body, its shadows, its
//! image and its border, in a box of `scenes/faded.json` that is faded to one half. The element tree says it where it can (the
//! alpha of the fill and of the shadow colour, the opacity of the image element: read from Rune's runtime with no GPU) and the
//! pixels where the tree cannot (a border is a stroke of a flat shape; the pixels are SwiftShader's, with the usual tolerance
//! of 8 and probes away from edges). The expected values come from the file: the box's opacity and the alpha of the colour it
//! names.

use canvas_ui_rune::LoadedAssets;
use rune::Runtime;
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, act, mini, near, render, runtime, software_adapter};

const FADED: &str = include_str!("scenes/faded.json");
const IMAGE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
/// The opacity of the faded boxes of the file, and the alpha of the shadow colour of `sb` (`#0000ff80`).
const OPACITY: f32 = 0.5;
const SHADOW_ALPHA: f32 = 128.0 / 255.0;

fn red_image(assets: &LoadedAssets) {
    assets.ready(IMAGE, 1, 1, vec![255, 0, 0, 255]);
}

fn faded(assets: &Rc<LoadedAssets>) -> Runtime<Mini> {
    runtime(mini(FADED, assets.clone()))
}

#[test]
fn the_fill_of_a_faded_box_with_an_element_is_faded() {
    let rt = faded(&Rc::new(LoadedAssets::default()));
    let e = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("box-fb"))
        .expect("a box with a gradient is an element");
    assert!(
        (e.fill.a - OPACITY).abs() < 1e-4,
        "the fill of a box at an opacity of {OPACITY} has an alpha of {}",
        e.fill.a
    );
}

#[test]
fn the_shadow_of_a_faded_box_is_faded() {
    let rt = faded(&Rc::new(LoadedAssets::default()));
    let pose = rt
        .presented_pose("shadow-sb")
        .expect("the box has a shadow element");
    let shadows = pose.shadows();
    assert_eq!(shadows.len(), 1);
    assert!(
        (shadows[0].color.a - OPACITY * SHADOW_ALPHA).abs() < 1e-3,
        "the shadow's alpha is the colour's times the box's opacity: {}",
        shadows[0].color.a
    );
}

#[test]
fn the_image_of_a_faded_box_is_faded() {
    let assets = Rc::new(LoadedAssets::default());
    red_image(&assets);
    let mut rt = faded(&assets);
    act(&mut rt, vec![]);
    let image = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("image-ib"))
        .expect("the image is drawn once it is ready");
    assert!(
        (image.opacity - OPACITY).abs() < 1e-4,
        "the image of a box at an opacity of {OPACITY} has an opacity of {}",
        image.opacity
    );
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
fn a_faded_box_is_faded_in_the_pixels_in_its_fill_shadow_image_and_border() {
    if !software_adapter() {
        return;
    }
    let assets = Rc::new(LoadedAssets::default());
    red_image(&assets);
    let p = render(mini(FADED, assets), "faded");
    // Colours at one half over the white page are half way to white (sRGB blending, as the faded gradient of `rich_pixels`).
    expect(&p, "the red fill at one half", (60, 45), [255, 128, 128]);
    // The blue of the shadow at one half of an alpha of one half: a quarter of the way from white to blue.
    expect(&p, "the shadow beyond the box", (195, 40), [191, 191, 255]);
    expect(&p, "the red image at one half", (270, 50), [255, 128, 128]);
    // The border of a box with an element (`bb`), and of a flat one (`pb`), both outside the box and at one half.
    expect(
        &p,
        "the border of a box with an element",
        (17, 145),
        [128, 128, 255],
    );
    expect(&p, "the border of a flat box", (137, 145), [128, 128, 255]);
}
