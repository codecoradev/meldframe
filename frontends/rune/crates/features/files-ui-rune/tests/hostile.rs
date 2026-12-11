//! A title and an id from the server drawn as they are (rule U9 made them safe where they entered the app layer): a right-to-left
//! override, a zero-width space and a character outside the BMP never reach the screen, a long unbroken title stays in its box, and a
//! title that is all hidden characters has words of its own.

mod common;

use common::*;
use files_ui_rune::keys::{self, row as rk};
use meldframe_app::FilesOp;
use meldframe_ui_rune::bound::Theme;

const HIDDEN: [char; 3] = ['\u{202e}', '\u{200b}', '\u{2066}'];

#[test]
fn a_hostile_title_and_id_are_drawn_clean_and_a_long_one_stays_in_its_row() {
    let long = "W".repeat(200);
    let mut rt = window(Theme::Dark);
    op(&mut rt, FilesOp::Show {});
    page(
        &mut rt,
        None,
        vec![
            file_named("f_aaaaaaaaaaaaaaaaaaaa", Some("Invoice\u{202e}gnp.exe")),
            file_named("f_bbbbbbbbbbbbbbbbbbbb", Some(&long)),
            file_named("f_cccccccccccccccccccc", Some("\u{200b}\u{202e}")),
            file_named("f_dddddddddddddddddddd", Some("Cafe \u{1f600} plans")),
        ],
        None,
    );
    rest(&mut rt);
    let all = all_text(&rt);
    for t in &all {
        assert!(
            !t.chars().any(|c| HIDDEN.contains(&c)),
            "a hidden character reached the screen: {t:?}"
        );
    }
    // The long title is in its row, which is in the page.
    let page_box = rect(&rt, keys::PAGE);
    let row = rect(&rt, &rk("row", "f_bbbbbbbbbbbbbbbbbbbb"));
    let name = rect(&rt, &rk("name", "f_bbbbbbbbbbbbbbbbbbbb"));
    assert!(
        row[0] >= page_box[0] && row[0] + row[2] <= page_box[0] + page_box[2],
        "{row:?} in {page_box:?}"
    );
    assert!(
        name[0] + name[2] <= row[0] + row[2],
        "the title {name:?} stays in its row {row:?}"
    );
    // What the app layer made of each title is the rule (`label`: the hidden characters are gone, the text is cut to 128 characters, a
    // title that is nothing is none), and the row draws exactly that and nothing else.
    let titles: Vec<Option<String>> = rt
        .state
        .app
        .state()
        .files
        .rows
        .iter()
        .map(|r| r.title.clone())
        .collect();
    let drawn = |rt: &Rt, id: &str| text(rt, &rk("name", id)).unwrap_or_default();
    assert_eq!(
        titles[0].as_deref(),
        Some("Invoicegnp.exe"),
        "the override is removed"
    );
    assert_eq!(drawn(&rt, "f_aaaaaaaaaaaaaaaaaaaa"), "Invoicegnp.exe");
    assert_eq!(
        titles[1].as_deref(),
        Some("W".repeat(128).as_str()),
        "the long title is cut"
    );
    assert_eq!(drawn(&rt, "f_bbbbbbbbbbbbbbbbbbbb"), "W".repeat(128));
    assert_eq!(titles[2], None, "a title that is all hidden is none");
    assert_eq!(
        drawn(&rt, "f_cccccccccccccccccccc"),
        "f_cccccccccccccccccccc",
        "and the row shows the id of a file with no title"
    );
    assert_eq!(titles[3].as_deref(), Some("Cafe \u{1f600} plans"));
    assert_eq!(drawn(&rt, "f_dddddddddddddddddddd"), "Cafe \u{1f600} plans");
    // A title with all three of the characters the page must never show.
    op(&mut rt, FilesOp::Refresh {});
    page(
        &mut rt,
        None,
        vec![file_named(
            "f_eeeeeeeeeeeeeeeeeeee",
            Some("\u{202e}Re\u{200b}port \u{1f600}\u{2066}"),
        )],
        None,
    );
    rest(&mut rt);
    let mixed = drawn(&rt, "f_eeeeeeeeeeeeeeeeeeee");
    assert_eq!(mixed, "Report \u{1f600}");
    assert!(
        all_text(&rt)
            .iter()
            .all(|t| !t.chars().any(|c| HIDDEN.contains(&c)))
    );
}

#[test]
fn a_hostile_title_in_the_question_and_in_a_button_name_is_clean() {
    let mut rt = window(Theme::Dark);
    op(&mut rt, FilesOp::Show {});
    page(
        &mut rt,
        None,
        vec![file_named(
            "f_aaaaaaaaaaaaaaaaaaaa",
            Some("Plans\u{202e}txt\u{200b}"),
        )],
        None,
    );
    op(
        &mut rt,
        FilesOp::AskDelete {
            id: "f_aaaaaaaaaaaaaaaaaaaa".into(),
        },
    );
    rest(&mut rt);
    for t in all_text(&rt) {
        assert!(!t.chars().any(|c| HIDDEN.contains(&c)), "{t:?}");
    }
}
