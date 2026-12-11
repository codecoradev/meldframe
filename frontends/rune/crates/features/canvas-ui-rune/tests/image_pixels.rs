//! What an image that went through the host looks like, read from the pixels Rune draws headless on SwiftShader's Vulkan (the pixels
//! are that adapter's; the tests print SKIPPED where `VK_ICD_FILENAMES` does not name it). `rich_pixels.rs` has the three fits for an
//! image settled by hand; these are for the whole path: a real PNG, the host's header check and decode (to the toolkit's linear
//! mips), and the picture the window shows, including what a refused file leaves.

use canvas_images_rune::ImageHost;

#[allow(dead_code)]
mod common;
#[path = "../../../ui/canvas-images-rune/tests/wait/mod.rs"]
mod wait;
use common::{Mini, mini, near, render, software_adapter};
use wait::wait_decoded;

const GOOD: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const BAD: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// A page with two squares of the same green fill: one with the good image over it, one with the bad one.
fn scene() -> String {
    include_str!("scenes/image_pixels.json")
        .replace("GOOD_ID", GOOD)
        .replace("BAD_ID", BAD)
}

/// A PNG of one colour, 16 by 8 (wider than the square it is drawn in, so `cover` crops it).
fn red_png() -> Vec<u8> {
    let (w, h) = (16u32, 8u32);
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("a png header");
    let row: Vec<u8> = (0..w).flat_map(|_| [220u8, 20, 20]).collect();
    writer
        .write_image_data(&row.repeat(h as usize))
        .expect("png data");
    drop(writer);
    out
}

#[test]
fn a_decoded_image_covers_its_box_in_its_own_colours_and_a_refused_one_leaves_the_fill() {
    if !software_adapter() {
        return;
    }
    let host = ImageHost::new();
    let make = mini(&scene(), host.assets());
    let probe_window: Mini = make();
    let asked = host.pump(&probe_window.app);
    assert_eq!(asked.len(), 2);
    host.bytes(GOOD, red_png());
    host.bytes(BAD, b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec());
    wait_decoded(&host);

    let p = render(make, "decoded");
    // The page is white, the good square is the image's red all over (the fill is under it and does not show), the bad one is the green
    // fill of the node.
    assert!(near(p.at(5, 5), [255, 255, 255], 8), "{:?}", p.at(5, 5));
    for (x, y) in [(40, 40), (70, 70), (100, 100), (30, 110), (110, 30)] {
        assert!(
            near(p.at(x, y), [220, 20, 20], 12),
            "good at {x},{y}: {:?}",
            p.at(x, y)
        );
    }
    for (x, y) in [(220, 40), (250, 70), (280, 100)] {
        assert!(
            near(p.at(x, y), [0, 204, 0], 8),
            "bad at {x},{y}: {:?}",
            p.at(x, y)
        );
    }
}
