//! The words of the plan, for the cases the app layer's states do not reach through a selected frame: a refusal that is not for size,
//! and a limit that is not a square.

use export_ui_rune::words::{NOTHING, png_text, scale_id, scale_label};
use meldframe_app_model::PngPlan;

fn refused(code: &str) -> PngPlan {
    PngPlan::Refused {
        code: code.into(),
        asked: None,
        fits: None,
    }
}

#[test]
fn a_refusal_that_is_not_for_size_says_there_is_nothing_to_export_and_never_shows_its_code() {
    for code in ["node_not_found", "invalid_scale", "something_new"] {
        assert_eq!(png_text(&refused(code), &[1.0], 100), NOTHING, "{code}");
    }
}

#[test]
fn the_limit_is_read_from_the_app_layer_as_a_side_and_a_scale_is_worded_without_a_trailing_zero() {
    let words = png_text(&refused("too_large"), &[0.5, 4.0], 2048 * 2048);
    assert!(words.contains("limit of 2048 × 2048 px"), "{words}");
    assert_eq!(
        ["0.5", "1", "2", "3", "4"].map(String::from),
        [0.5, 1.0, 2.0, 3.0, 4.0].map(scale_id)
    );
    assert_eq!(
        ["0.5x", "1x", "2x", "3x", "4x"].map(String::from),
        [0.5, 1.0, 2.0, 3.0, 4.0].map(scale_label)
    );
}
