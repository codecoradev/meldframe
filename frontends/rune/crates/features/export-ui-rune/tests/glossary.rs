//! The words of the section against the `_Avoid_` words of `GLOSSARY.md`: every text, label and description of every state that has a
//! golden, and each table of words that can be reached without drawing. What this does not reach: a word that only a state no test
//! draws would put on the screen, and the words of the dialog (`tests/dialog_glossary.rs`).

mod common;

use common::avoided::assert_none_avoided;
use common::states::states;
use export_ui_rune::words::{NOTHING, png_text, scale_label};
use meldframe_app_model::{PngPlan, RasterRect, RasterSize};
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::words::visible_words;

#[test]
fn no_text_of_any_state_with_a_golden_is_a_word_the_glossary_avoids() {
    let mut seen = 0;
    for (name, rt) in states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(!words.is_empty(), "{name} drew no words");
        seen += words.len();
        assert_none_avoided(words.iter().map(String::as_str));
    }
    assert!(seen > 40, "the scan found the words of the states: {seen}");
}

#[test]
fn no_word_of_the_plan_is_one_the_glossary_avoids() {
    let size = |scale: f64| RasterSize {
        scale,
        width: 10,
        height: 10,
    };
    let mut all = vec![NOTHING.to_owned()];
    for fits in [None, Some(size(2.0))] {
        for scales in [&[0.5, 4.0][..], &[]] {
            let refused = PngPlan::Refused {
                code: "too_large".into(),
                asked: Some(size(4.0)),
                fits,
            };
            all.push(png_text(&refused, scales, 4096 * 4096));
        }
    }
    all.push(png_text(
        &PngPlan::Refused {
            code: "too_large".into(),
            asked: None,
            fits: None,
        },
        &[],
        4096 * 4096,
    ));
    all.push(png_text(
        &PngPlan::Ready {
            rect: RasterRect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            scale: 1.0,
            width: 1,
            height: 1,
            file: "A.png".into(),
        },
        &[],
        0,
    ));
    all.extend([0.5, 1.0, 4.0].map(scale_label));
    assert!(all.len() >= 9, "{all:?}");
    assert_none_avoided(all.iter().map(String::as_str));
}
