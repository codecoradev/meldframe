//! The file list page over the real app layer: the rows with their title or id, the states of a list that is loading, failed or empty,
//! Create file, Load more, the note that the open file is gone and the words of a refusal. What a press asks of the app layer is read from
//! the effects it kept, and what the server says is handed to it as the raw answers a shell hands over.

mod common;

use common::states::{error, three};
use common::*;
use files_ui_rune::keys::{self, row as rk};
use meldframe_app::{FilesAnswer, FilesOp, FilesRequest};
use meldframe_ui_rune::bound::Theme;

fn open() -> Rt {
    let mut rt = window(Theme::Dark);
    open_with(&mut rt, three());
    rest(&mut rt);
    rt
}

fn has(rt: &Rt, key: String) -> bool {
    element(rt, &key).is_some()
}

#[test]
fn showing_the_page_reads_the_first_page_and_says_it_is_loading() {
    let mut rt = window(Theme::Dark);
    op(&mut rt, FilesOp::Show {});
    assert_eq!(rt.state.requests, [FilesRequest::FetchPage { after: None }]);
    assert_eq!(
        text(&rt, keys::LOADING).as_deref(),
        Some("Loading files\u{2026}")
    );
    assert_eq!(text(&rt, keys::TITLE).as_deref(), Some("Files"));
}

#[test]
fn a_row_shows_the_title_or_the_id_of_a_file_that_has_none_and_the_time_it_changed() {
    let rt = open();
    assert_eq!(
        text(&rt, &rk("name", &fid(3))).as_deref(),
        Some("Landing page")
    );
    // A file with no title shows its id, and the small text does not say it twice.
    assert_eq!(
        text(&rt, &rk("name", &fid(2))).as_deref(),
        Some(fid(2).as_str())
    );
    let meta = |n| text(&rt, &rk("meta", &fid(n))).expect("meta");
    assert_eq!(
        meta(3),
        format!("{} \u{b7} Updated 2023-11-14 22:13 UTC", fid(3))
    );
    assert_eq!(meta(2), "Updated 2023-11-14 20:43 UTC");
}

#[test]
fn each_row_is_a_group_named_for_its_file_and_its_buttons_are_named_for_it_too() {
    let rt = open();
    let row = element(&rt, &rk("row", &fid(3))).expect("the row");
    assert_eq!(row.label.as_deref(), Some("Landing page"));
    for (kind, word) in [("open", "Open"), ("rename", "Rename"), ("delete", "Delete")] {
        let b = element(&rt, &rk(kind, &fid(3))).expect("the button");
        assert_eq!(
            b.label.as_deref(),
            Some(format!("{word} Landing page").as_str())
        );
        let [_, _, w, h] = b.rect;
        assert!(w >= 24.0 && h >= 24.0, "{kind}: {w} by {h}");
    }
    // The button of a file with no title is named by its id.
    let b = element(&rt, &rk("open", &fid(2))).expect("the button");
    assert_eq!(
        b.label.as_deref(),
        Some(format!("Open {}", fid(2)).as_str())
    );
}

#[test]
fn the_file_the_editor_has_open_says_so() {
    let mut rt = open();
    op(&mut rt, FilesOp::SetCurrent { id: Some(fid(3)) });
    let meta = text(&rt, &rk("meta", &fid(3))).expect("meta");
    assert!(meta.contains("Open now"), "{meta}");
    let other = text(&rt, &rk("meta", &fid(2))).expect("meta");
    assert!(!other.contains("Open now"), "{other}");
}

#[test]
fn open_asks_the_app_layer_to_open_the_file_and_the_open_one_just_goes_back() {
    let mut rt = open();
    press(&mut rt, &rk("open", &fid(3)));
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::Open { id: fid(3) })
    );
    let mut rt = open();
    op(&mut rt, FilesOp::SetCurrent { id: Some(fid(3)) });
    let n = rt.state.requests.len();
    press(&mut rt, &rk("open", &fid(3)));
    assert_eq!(
        rt.state.requests.len(),
        n,
        "the open file is not asked for again"
    );
    assert!(
        !rt.state.app.state().files.shown,
        "the page gives way to the editor"
    );
}

#[test]
fn create_file_asks_for_a_file_with_no_title_and_waits_for_the_answer() {
    let mut rt = open();
    press(&mut rt, keys::CREATE);
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::Create { title: None })
    );
    // One create is out at a time: the button is off.
    assert!(disabled(&rt, keys::CREATE));
    let created = serde_json::json!({ "file": file(9, None, T + MIN) });
    answer(
        &mut rt,
        FilesAnswer::Created {
            status: 201,
            body: created.to_string(),
        },
    );
    assert!(has(&rt, rk("row", &fid(9))), "the new file is listed");
    assert!(!disabled(&rt, keys::CREATE));
}

#[test]
fn an_empty_workspace_says_so_and_offers_create_file() {
    let mut rt = window(Theme::Dark);
    open_with(&mut rt, Vec::new());
    assert_eq!(text(&rt, keys::EMPTY).as_deref(), Some("No files yet."));
    press(&mut rt, keys::EMPTY_CREATE);
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::Create { title: None })
    );
}

#[test]
fn a_list_that_could_not_be_read_says_so_and_try_again_reads_it_again() {
    let mut rt = window(Theme::Dark);
    op(&mut rt, FilesOp::Show {});
    answer(
        &mut rt,
        FilesAnswer::Page {
            after: None,
            status: 503,
            body: error("unavailable"),
        },
    );
    assert_eq!(
        text(&rt, keys::FAILED).as_deref(),
        Some("The files could not be loaded. Try again.")
    );
    assert!(
        !has(&rt, keys::EMPTY.to_owned()),
        "a failed read is not an empty list"
    );
    let before = rt.state.requests.len();
    press(&mut rt, keys::TRY_AGAIN);
    assert_eq!(rt.state.requests.len(), before + 1);
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::FetchPage { after: None })
    );
}

#[test]
fn a_signed_out_list_says_so_and_has_no_try_again() {
    let mut rt = window(Theme::Dark);
    op(&mut rt, FilesOp::Show {});
    answer(
        &mut rt,
        FilesAnswer::Page {
            after: None,
            status: 401,
            body: error("unauthenticated"),
        },
    );
    assert_eq!(
        text(&rt, keys::FAILED).as_deref(),
        Some("You are signed out. Nothing was changed. Sign in again.")
    );
    assert!(!has(&rt, keys::TRY_AGAIN.to_owned()));
}

#[test]
fn load_more_reads_the_page_after_the_cursor_and_adds_its_rows() {
    let mut rt = window(Theme::Dark);
    op(&mut rt, FilesOp::Show {});
    page(&mut rt, None, three(), Some("1700000000000:f_x"));
    assert!(has(&rt, keys::MORE.to_owned()));
    press(&mut rt, keys::MORE);
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::FetchPage {
            after: Some("1700000000000:f_x".into())
        })
    );
    page(
        &mut rt,
        Some("1700000000000:f_x"),
        vec![file(7, Some("Older"), T - 9000 * MIN)],
        None,
    );
    assert!(has(&rt, rk("row", &fid(7))));
    assert!(!has(&rt, keys::MORE.to_owned()), "no page is left");
}

#[test]
fn a_refusal_is_said_in_words_never_in_the_servers_sentence_and_dismiss_takes_it_away() {
    let mut rt = open();
    press(&mut rt, keys::CREATE);
    answer(
        &mut rt,
        FilesAnswer::Created {
            status: 409,
            body: error("files_full"),
        },
    );
    let said = text(&rt, "files-refusal-text").expect("the line");
    assert!(said.contains("as many files as it may"), "{said}");
    assert!(
        !all_text(&rt)
            .iter()
            .any(|t| t.contains("words for a developer")),
        "the server's sentence is never shown"
    );
    press(&mut rt, keys::DISMISS);
    assert!(!has(&rt, keys::REFUSAL.to_owned()));
}

#[test]
fn a_code_with_no_words_gets_the_general_sentence() {
    let mut rt = open();
    press(&mut rt, keys::CREATE);
    answer(
        &mut rt,
        FilesAnswer::Created {
            status: 409,
            body: error("something_new"),
        },
    );
    let said = text(&rt, "files-refusal-text").expect("the line");
    assert_eq!(said, files_ui_rune::GENERAL);
}

#[test]
fn the_note_that_the_open_file_is_gone_is_in_a_status_region_with_its_words() {
    let mut rt = open();
    op(&mut rt, FilesOp::SetCurrent { id: Some(fid(3)) });
    assert!(element(&rt, keys::STATUS).is_some_and(|s| s.role == "status"));
    assert!(!has(&rt, keys::GONE.to_owned()));
    op(&mut rt, FilesOp::Deleted {});
    assert_eq!(
        text(&rt, "files-gone-text").as_deref(),
        Some("This file was deleted.")
    );
    let mut rt = open();
    op(&mut rt, FilesOp::SetCurrent { id: Some(fid(3)) });
    op(&mut rt, FilesOp::Replaced {});
    assert_eq!(
        text(&rt, "files-gone-text").as_deref(),
        Some("This file changed under you; its history restarted.")
    );
}

#[test]
fn tab_visits_the_header_then_each_row_left_to_right_in_order() {
    let mut rt = open();
    let stops = tab_stops(&mut rt);
    let mut want = vec![keys::REFRESH.to_owned(), keys::CREATE.to_owned()];
    for n in [3, 2, 1] {
        want.extend(["open", "rename", "delete"].map(|k| rk(k, &fid(n))));
    }
    assert_eq!(stops, want);
}

#[test]
fn return_and_space_press_a_focused_button() {
    for k in [rune::Key::Enter, rune::Key::Text(" ".into())] {
        let mut rt = open();
        tab_to(&mut rt, &rk("rename", &fid(3)));
        key(&mut rt, k);
        assert_eq!(
            rt.state.app.state().files.renaming.as_deref(),
            Some(fid(3).as_str())
        );
    }
}

#[test]
fn refresh_reads_the_list_again_and_a_file_made_meanwhile_shows_after_the_answer() {
    let mut rt = open();
    assert!(
        !disabled(&rt, keys::REFRESH),
        "a loaded list can be read again"
    );
    rt.state.requests.clear();
    press(&mut rt, keys::REFRESH);
    assert_eq!(rt.state.requests, [FilesRequest::FetchPage { after: None }]);
    assert!(
        disabled(&rt, keys::REFRESH),
        "one read at a time: the button waits for the answer"
    );
    page(
        &mut rt,
        None,
        vec![
            file(4, Some("Made by an agent"), T),
            file(3, Some("Landing page"), T),
        ],
        None,
    );
    assert!(has(&rt, rk("row", &fid(4))), "the new file is listed");
    assert!(
        !has(&rt, rk("row", &fid(1))),
        "a file that was deleted is not"
    );
    assert!(!disabled(&rt, keys::REFRESH));
}
