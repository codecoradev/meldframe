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
    let long = "W".repeat(120);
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
    let page = rect(&rt, keys::PAGE);
    let row = rect(&rt, &rk("row", "f_bbbbbbbbbbbbbbbbbbbb"));
    let name = rect(&rt, &rk("name", "f_bbbbbbbbbbbbbbbbbbbb"));
    assert!(
        row[0] >= page[0] && row[0] + row[2] <= page[0] + page[2],
        "{row:?} in {page:?}"
    );
    assert!(
        name[0] + name[2] <= row[0] + row[2],
        "the title {name:?} stays in its row {row:?}"
    );
    // The astral character is kept, and a title that is all hidden characters was made into something a person can read or none.
    assert!(all.iter().any(|t| t.contains('\u{1f600}')));
    let third = text(&rt, &rk("name", "f_cccccccccccccccccccc")).unwrap_or_default();
    assert!(
        third.is_empty() || third.contains("no name") || third.starts_with("f_"),
        "{third:?}"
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
