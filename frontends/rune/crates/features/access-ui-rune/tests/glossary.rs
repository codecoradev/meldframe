//! The words of the bar and of both screens against the `_Avoid_` words of `GLOSSARY.md` (`meldframe_ui_rune::gallery::glossary`, which
//! reads the file): every text, label and description of each state that has a golden, and the word tables that can be reached without
//! drawing (a refusal, a state, a kind of change). What this does not reach: a word that only a state no test draws would show.

mod common;

use access_ui_rune::{GENERAL, LOAD_FAILED, WORDS, kind_words, status_words};
use common::states::states;
use common::*;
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
    all.push(GENERAL.to_owned());
    all.push(LOAD_FAILED.to_owned());
    for kind in [
        "remove_node",
        "remove_file",
        "update_node",
        "add_node",
        "set_variable",
    ] {
        all.push(kind_words(kind));
    }
    let mut rt = window(Theme::Dark);
    agents_with(
        &mut rt,
        vec![
            grant(1, "Claude", "pending", &["read"], T),
            grant(2, "Helper", "active", &["read", "change", "delete"], T),
            ended(
                grant(3, "Zed", "revoked", &["read"], T),
                "revoked",
                "failed",
                T,
            ),
            ended(
                grant(4, "Vim", "revoked", &["read"], T),
                "denied",
                "none",
                T,
            ),
            ended(
                grant(5, "Ed", "revoked", &["read"], T),
                "revoked",
                "confirmed",
                T,
            ),
        ],
    );
    for r in &rt.state.app.state().access.agents.rows {
        all.push(status_words(r));
        all.extend(r.lines.iter().map(|l| l.text.clone()));
    }
    assert_none_avoided(all.iter().map(String::as_str), &[]);
}
