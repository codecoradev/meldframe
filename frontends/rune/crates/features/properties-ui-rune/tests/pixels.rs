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

use common::snap::{self, has_adapter, shot};
use common::{FILE, input, must, window_laid};
use meldframe_app::{FillKind, Property};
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

#[test]
fn the_bar_of_a_gradient_runs_from_the_first_stop_to_the_last_in_the_pixels() {
    // The tree dump holds the colour of a fill and not a gradient painted over it, so only the pixels can say the bar is drawn.
    if !has_adapter() {
        return;
    }
    for theme in Theme::ALL {
        let props = vec![Property::FillType(FillKind::Linear)];
        let rt = common::window_set("r1", theme, props.clone());
        let g = rt
            .state
            .app
            .state()
            .properties
            .clone()
            .unwrap()
            .gradient
            .unwrap();
        let bar = must(&rt, "prop-gradient-bar").rect;
        let shot = snap::shot_set(FILE, &["r1"], theme, false, props);
        let y = bar[1] + bar[3] / 2.0;
        let ends = [bar[0] + 3.0, bar[0] + bar[2] - 3.0];
        for (x, stop) in ends.into_iter().zip([&g.stops[0], &g.stops[1]]) {
            let want = eight_bit_of(&stop.color);
            let got = shot.at(x, y);
            for i in 0..3 {
                assert!(
                    (got[i] - want[i]).abs() <= 12.0,
                    "{}: x {x}, channel {i}: {got:?}, the stop is {want:?}",
                    theme.name()
                );
            }
        }
        // And it is a gradient, not one colour: the middle is between the two ends.
        let (a, b, mid) = (
            shot.at(ends[0], y),
            shot.at(ends[1], y),
            shot.at(bar[0] + bar[2] / 2.0, y),
        );
        assert!(
            (0..3).any(|i| (a[i] - b[i]).abs() > 20.0),
            "the stops differ in this test"
        );
        assert!((0..3).all(|i| mid[i] >= a[i].min(b[i]) - 3.0 && mid[i] <= a[i].max(b[i]) + 3.0));
    }
}

/// The 8-bit RGB of a `#rrggbb` stop colour.
fn eight_bit_of(hex: &str) -> [f32; 3] {
    let byte = |i: usize| {
        f32::from(u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).expect("a hex byte"))
    };
    [byte(0), byte(1), byte(2)]
}
