//! The words of the page against the `_Avoid_` words of `GLOSSARY.md` (`meldframe_ui_rune::gallery::glossary`, which reads the file):
//! every text, label and description of each state that has a golden, and the word tables that can be reached without drawing.

mod common;

use common::states::states;
use files_ui_rune::{EMPTY, GENERAL, HEADING, LOADING, WORDS, failed_words, gone_words};
use meldframe_app::FileGone;
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::glossary::assert_none_avoided;
use meldframe_ui_rune::gallery::words::visible_words;

#[test]
fn no_text_of_any_state_with_a_golden_is_a_word_the_glossary_avoids() {
    let mut seen = 0;
    for (name, rt) in states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(!words.is_empty(), "{name} drew no words");
        seen += words.len();
        assert_none_avoided(words.iter().map(String::as_str), &[]);
    }
    assert!(seen > 100, "the scan found the words of the states: {seen}");
}

#[test]
fn no_word_of_a_table_of_words_is_one_the_glossary_avoids() {
    let mut all: Vec<String> = WORDS.iter().map(|(_, w)| (*w).to_owned()).collect();
    all.extend([GENERAL, EMPTY, HEADING, LOADING].map(str::to_owned));
    all.push(failed_words("unavailable").to_owned());
    all.push(failed_words("unauthenticated").to_owned());
    all.push(gone_words(FileGone::Deleted).to_owned());
    all.push(gone_words(FileGone::Replaced).to_owned());
    assert_none_avoided(all.iter().map(String::as_str), &[]);
}
