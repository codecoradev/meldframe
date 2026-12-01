//! What the element tree cannot say, read in the pixels of Rune's headless render (E8.3.4): the dimming of a disabled field. The dump
//! has the layer opacity as 1 for the box and no ring or dimming at all, so a field that was disabled in the tree and not on the screen
//! would pass every golden.
//!
//! Needs a Vulkan adapter: on Linux with no GPU, SwiftShader's (`VK_ICD_FILENAMES=<path>/vk_swiftshader_icd.json`, the one in a
//! Playwright Chromium install). Without one it prints SKIPPED, as the kit's pixel test does, so pull request CI, which names none,
//! does not run it (`MELDFRAME_REQUIRE_GPU` makes that a failure). The pixels are that adapter's, so a few are read with a tolerance of 2
//! of 255. The field fill and the card are 8 levels apart in the dark theme and 11 in the light one, so this proves a dimmed field
//! against an undimmed one (the half of the table, to 2 levels) and cannot tell 0.5 from 0.4: the kit's own pixel test reads the dimming
//! of its controls on a darker ground.

mod common;

use common::snap::{has_adapter, shot};
use common::{FILE, input, must, window_laid};
use meldframe_ui_rune::bound::{Colour, Theme, colour, opacity};

fn eight_bit(theme: Theme, role: Colour) -> [f32; 3] {
    let hex = colour(theme, role).hex();
    let byte = |i: usize| {
        f32::from(u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).expect("a hex byte"))
    };
    [byte(0), byte(1), byte(2)]
}

/// The point at the left padding of the box of `field`, where the field fill shows and no text is.
fn probe(rt: &common::Rt, field: &str) -> (f32, f32) {
    let editor = input(rt, field).rect;
    let boxed = must(rt, &format!("prop-{field}")).rect;
    (editor[0] - 8.0, boxed[1] + 24.0 + 16.0)
}

#[test]
fn a_disabled_field_is_dimmed_to_the_half_of_the_table_over_the_card_and_an_enabled_one_is_not() {
    if !has_adapter() {
        return;
    }
    for theme in Theme::ALL {
        let rt = window_laid(common::nodes(FILE), &["kid"], theme);
        let shot = shot(FILE, &["kid"], theme, true);
        let (field, card) = (
            eight_bit(theme, Colour::Field),
            eight_bit(theme, Colour::Surface),
        );
        let enabled = shot.at(probe(&rt, "w").0, probe(&rt, "w").1);
        let disabled = shot.at(probe(&rt, "x").0, probe(&rt, "x").1);
        let half = opacity::DISABLED;
        for i in 0..3 {
            let want = field[i] * half + card[i] * (1.0 - half);
            assert!(
                (disabled[i] - want).abs() <= 2.0,
                "{}: disabled channel {i}: {disabled:?}, want about {want}",
                theme.name()
            );
            assert!(
                (enabled[i] - field[i]).abs() <= 2.0,
                "{}: enabled channel {i}: {enabled:?} is the field fill {field:?}",
                theme.name()
            );
        }
    }
}
