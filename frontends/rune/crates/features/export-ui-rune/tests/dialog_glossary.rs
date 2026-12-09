//! The words of the dialog against the `_Avoid_` words of `GLOSSARY.md`: every text, label and description of every state that has a
//! golden, and the words of the tables. What this does not reach: a word that only a state no test draws would put on the screen. The
//! preview shows the exported file, whose words are the file's, and are scanned with the rest: the fixtures hold none of the avoided words.

mod common;

use common::avoided::assert_none_avoided;
use common::states_dialog::states;
use export_ui_rune::words::{copy_failed, error_text, review_text, save_failed, size_text};
use meldframe_io_core::IoError;
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::words::visible_words;

#[test]
fn no_text_of_any_state_with_a_golden_is_a_word_the_glossary_avoids() {
    let mut seen = 0;
    for (name, rt) in states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(words.len() > 20, "{name} drew its words");
        seen += words.len();
        assert_none_avoided(words.iter().map(String::as_str));
    }
    assert!(seen > 600, "the scan found the words of the states: {seen}");
}

#[test]
fn no_word_of_a_table_of_words_is_one_the_glossary_avoids() {
    let mut all: Vec<String> = Vec::new();
    for e in [IoError::Unavailable, IoError::Refused, IoError::Failed] {
        all.extend([copy_failed(e).to_owned(), save_failed(e).to_owned()]);
    }
    all.push(export_ui_rune::NO_PNG_IN_BROWSER.to_owned());
    for n in [None, Some(0), Some(1), Some(7)] {
        all.extend(review_text(n));
    }
    for b in [None, Some(0), Some(1), Some(2048), Some(3_000_000)] {
        all.push(size_text(b));
    }
    let mut rt = states(Theme::Dark)
        .into_iter()
        .find(|(n, _)| n.starts_with("dialog-html-too-large"))
        .expect("the state")
        .1;
    let d = rt
        .state
        .app
        .state()
        .export
        .dialog
        .clone()
        .expect("a dialog");
    all.extend(error_text(&d));
    rt.frame(0.0);
    assert!(all.len() >= 12, "{all:?}");
    assert_none_avoided(all.iter().map(String::as_str));
}
