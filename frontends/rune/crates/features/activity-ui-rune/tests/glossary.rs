//! The words of the panel against the `_Avoid_` words of `GLOSSARY.md`: every text, label and description of every state that has a
//! golden (busy, a headerless batch, the questions, the status lines, no checkpoints) and of the hostile names scenario (`app.rs`), and
//! each word table that can be reached without drawing. The words of a refusal are scanned in `message.rs`.
//! What this does not reach: a word that only a state no test draws would put on the screen.

mod common;

use activity_ui_rune::{
    checkpoint_words, create_why_not, lane_summary, lane_views, review_count_line, review_words,
    status_words,
};
use common::avoided::{assert_none_avoided, visible_words};
use common::states::states;
use common::*;
use meldframe_app_model::{CheckpointsStatus, ReviewState};
use meldframe_ui_rune::bound::Theme;

#[test]
fn no_text_of_any_state_with_a_golden_is_a_word_the_glossary_avoids() {
    let mut seen = 0;
    for (name, rt) in states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(!words.is_empty(), "{name} drew no words");
        seen += words.len();
        assert_none_avoided(words.iter().map(String::as_str));
    }
    assert!(seen > 300, "the scan found the words of the states: {seen}");
}

#[test]
fn no_word_of_a_table_of_words_is_one_the_glossary_avoids() {
    let d = fixtures::busy();
    let mut all: Vec<String> = Vec::new();
    for l in lane_views(&d.activity, OWN) {
        all.push(lane_summary(&l));
        all.extend([l.kind_words.to_owned(), l.state_words.to_owned()]);
    }
    // Every status a row can have (the rows of `busy` are applied and partial), each also as a partial row with no command count.
    for status in ["applied", "partial", "building", "headerless"] {
        for commands in [serde_json::json!(4), serde_json::Value::Null] {
            let r = value(fixtures::row(
                CLAUDE,
                "b9",
                Some(9),
                serde_json::json!({"status": status, "commands": commands}),
            ));
            all.push(status_words(&r));
        }
    }
    for r in &d.activity.rows {
        for (_, label) in activity_ui_rune::review_choices(r, true) {
            all.push(label.to_owned());
        }
    }
    for s in [
        ReviewState::Unreviewed,
        ReviewState::Accepted,
        ReviewState::NeedsReview,
    ] {
        all.push(review_words(s).to_owned());
    }
    for kind in ["manual", "runStart", "beforeRevert", "beforeRestore"] {
        let c = value(fixtures::checkpoint(
            "cp9",
            9,
            9,
            kind,
            serde_json::json!({}),
        ));
        all.push(checkpoint_words(&c));
    }
    for n in [None, Some(0), Some(1), Some(3)] {
        all.extend(review_count_line(n));
    }
    for status in [
        CheckpointsStatus::Unread,
        CheckpointsStatus::Absent,
        CheckpointsStatus::Loaded,
    ] {
        all.extend(create_why_not(false, status).map(str::to_owned));
    }
    assert!(all.len() > 25, "the scan found the words: {}", all.len());
    assert_none_avoided(all.iter().map(String::as_str));
}
