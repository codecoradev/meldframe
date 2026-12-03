//! The words of the banners and the toast against the `_Avoid_` terms of `GLOSSARY.md` (`meldframe_ui_rune::gallery::glossary` reads them from the
//! glossary): every text, label and description of every state that has a golden, and each table of words that can be reached
//! without drawing (the notices). What this does not reach: a word that only a state
//! no test draws would put on the screen.

mod common;

use common::live::layer_states;
use feedback_ui_rune::{codes, image_problem, notice_for};
use meldframe_app::Event;
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::glossary::assert_none_avoided;
use meldframe_ui_rune::gallery::words::visible_words;

#[test]
fn no_text_of_any_state_with_a_golden_is_a_term_the_glossary_avoids() {
    let mut seen = 0;
    for (name, rt) in layer_states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(
            name.starts_with("nothing-to-say") == words.is_empty(),
            "{name}: {words:?}"
        );
        seen += words.len();
        assert_none_avoided(words.iter().map(String::as_str), &[]);
    }
    assert!(seen > 12, "the scan found the words of the states: {seen}");
}

#[test]
fn no_notice_of_any_code_is_a_term_the_glossary_avoids() {
    let mut all: Vec<String> = Vec::new();
    for code in codes() {
        all.extend(notice_for(&Event::Refused { code: code.into() }));
        all.extend(notice_for(&Event::OpRejected {
            key: "k".into(),
            code: code.into(),
            node: None,
            retryable: false,
        }));
    }
    all.push(
        notice_for(&Event::Refused {
            code: "made_up".into(),
        })
        .expect("said"),
    );
    all.push(image_problem("decode"));
    assert!(all.len() > 40, "{}", all.len());
    assert_none_avoided(all.iter().map(String::as_str), &[]);
}
