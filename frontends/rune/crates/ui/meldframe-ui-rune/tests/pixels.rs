//! What a golden of the element tree cannot say, read in the pixels of Rune's headless render (E8.3.1): the focus ring of a button
//! is drawn at the width, the offset and the colour of the tokens, and a disabled control is drawn at the opacity of the table.
//! The render needs a Vulkan adapter: on Linux with no GPU, SwiftShader's (`VK_ICD_FILENAMES=<path>/vk_swiftshader_icd.json`);
//! without one the test prints SKIPPED, as the render test of the desktop shell does (`MELDFRAME_REQUIRE_GPU` makes that a
//! failure). The pixels are that adapter's, so the test reads a few of them with a tolerance and keeps no PNG.

use meldframe_ui_rune::bound::{self, Colour, Theme, opacity, stroke};
use meldframe_ui_rune::gallery::{self, Gallery, Kind, Six};

/// The RGB of the pixel at (x, y) of the render of a scene.
struct Shot {
    width: usize,
    rgba: Vec<u8>,
}

impl Shot {
    fn at(&self, x: usize, y: usize) -> [f32; 3] {
        let i = (y * self.width + x) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]].map(f32::from)
    }
}

fn shot(kind: Kind, six: Six) -> Shot {
    let path = std::env::temp_dir().join(format!(
        "meldframe-kit-{}-{}-{:?}.png",
        std::process::id(),
        kind.name(),
        six
    ));
    gallery::snap(&Gallery::new(kind, six, Theme::Dark), &path).expect("the headless render runs");
    let decoder = png::Decoder::new(std::fs::File::open(&path).expect("the png"));
    let mut reader = decoder.read_info().expect("a png");
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).expect("a frame");
    std::fs::remove_file(&path).ok();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    Shot {
        width: info.width as usize,
        rgba,
    }
}

/// The 8-bit sRGB of a role (a Rune colour holds linear channels; its hex is what is on screen).
fn srgb8(role: Colour) -> [f32; 3] {
    let hex = bound::colour(Theme::Dark, role).hex();
    [1, 3, 5].map(|i| f32::from(u8::from_str_radix(&hex[i..i + 2], 16).expect("hex")))
}

fn near(got: [f32; 3], want: [f32; 3], what: &str) {
    assert!(
        got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 6.0),
        "{what}: {got:?} is not {want:?}"
    );
}

#[test]
fn the_ring_and_the_dimming_are_the_tokens_in_the_pixels_of_a_headless_render() {
    let software = std::env::var("VK_ICD_FILENAMES").is_ok_and(|v| v.contains("swiftshader"));
    if !software {
        assert!(
            std::env::var_os("MELDFRAME_REQUIRE_GPU").is_none(),
            "MELDFRAME_REQUIRE_GPU is set and VK_ICD_FILENAMES names no SwiftShader ICD"
        );
        eprintln!(
            "SKIPPED: VK_ICD_FILENAMES does not name SwiftShader's Vulkan; the pixels are that adapter's"
        );
        return;
    }
    // The page puts a control a step of space in (16), and a button is 32 high: its middle row is 32, and its left edge is x = 16.
    let (left, middle) = (16usize, 32usize);
    let (offset, width) = (stroke::FOCUS_OFFSET as usize, stroke::FOCUS as usize);
    // The ring is `width` wide, `offset` clear of the edge: for a 2 and a 2, the pixels 12 and 13 left of the button.
    let ring = [left - offset - width, left - offset - 1];
    let canvas = srgb8(Colour::Canvas);
    let (rest, focus) = (
        shot(Kind::Secondary, Six::Default),
        shot(Kind::Secondary, Six::Focus),
    );
    for x in ring {
        near(
            focus.at(x, middle),
            srgb8(Colour::Selection),
            "the ring is the selection colour",
        );
        near(rest.at(x, middle), canvas, "no ring at rest");
    }
    near(
        focus.at(ring[0] - 1, middle),
        canvas,
        "nothing outside the ring",
    );
    near(
        focus.at(left - offset, middle),
        canvas,
        "and clear of the button for the offset",
    );
    // A disabled primary button over the canvas: half of the accent and half of the page, where no text is (4 points in).
    let (on, off) = (
        shot(Kind::Primary, Six::Default),
        shot(Kind::Primary, Six::Disabled),
    );
    near(
        on.at(left + 4, middle),
        srgb8(Colour::AccentStrong),
        "primary at rest",
    );
    let half = opacity::DISABLED;
    let want = [0, 1, 2]
        .map(|i| (srgb8(Colour::AccentStrong)[i] * half + canvas[i] * (1.0 - half)).round());
    near(
        off.at(left + 4, middle),
        want,
        "disabled is the opacity of the table",
    );
}
