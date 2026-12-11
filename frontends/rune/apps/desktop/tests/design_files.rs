//! The file list page in the editor root (ADR-0029, slice 2), through Rune's headless runtime and the real app layer: the File menu's Files
//! entry and the palette's take the window to the list, the list is read and drawn, a press asks the app layer, which asks the transport
//! (the effects the shell kept in its outbox), Open on a row makes the shell start on that file, the question before a delete names the
//! file and holds the delete back until it is answered, and a file that is gone is said on the page. The rows, the words and the keys are
//! `files-ui-rune`'s tests, and the requests' paths and bodies `meldframe-net-files`'s. Headless on Linux: no browser, no server (the
//! answers are made up).

use files_ui_rune::keys;
use meldframe_app::{Action, Effect, FilesAnswer, FilesOp, FilesRequest, Wire};
use rune::Key;
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::design::*;

const T: u64 = 1_700_000_000_000;

fn requests(rt: &Rt) -> Vec<FilesRequest> {
    rt.state
        .outbox()
        .iter()
        .filter_map(|e| match e {
            Effect::Files { request } => Some(request.clone()),
            _ => None,
        })
        .collect()
}

fn answer(rt: &mut Rt, answer: FilesAnswer) {
    act(
        rt,
        vec![Action::Wire {
            wire: Wire::Files { answer },
        }],
    );
}

fn two_files() -> FilesAnswer {
    FilesAnswer::Page {
        after: None,
        status: 200,
        body: json!({"files": [
            {"id": "f_one", "title": "Landing page", "seq": 3, "createdAt": T - 60_000, "updatedAt": T},
            {"id": "f_two", "seq": 1, "createdAt": T - 120_000, "updatedAt": T - 90_000}
        ]})
        .to_string(),
    }
}

/// The window over a file, taken to the list by the File menu.
fn list() -> Rt {
    let mut rt = window(&["r1"]);
    click(&mut rt, "file-menu");
    click(&mut rt, "files");
    answer(&mut rt, two_files());
    rt
}

#[test]
fn the_file_menu_takes_the_window_to_the_list_and_reads_it() {
    let mut rt = window(&["r1"]);
    assert!(element(&rt, keys::PAGE).is_none(), "the editor is shown");
    click(&mut rt, "file-menu");
    assert_eq!(must(&rt, "files").label.as_deref(), Some("Files"));
    click(&mut rt, "files");
    assert!(rt.state.app().state().files.shown);
    assert!(
        element(&rt, keys::PAGE).is_some(),
        "the page replaces the editor"
    );
    assert!(
        element(&rt, "right-card").is_none(),
        "no card of the editor is drawn"
    );
    assert_eq!(requests(&rt), [FilesRequest::FetchPage { after: None }]);
    assert!(
        element(&rt, keys::LOADING).is_some(),
        "it says it is loading until the answer"
    );
    answer(&mut rt, two_files());
    assert!(element(&rt, &keys::row("open", "f_one")).is_some());
    assert!(element(&rt, &keys::row("open", "f_two")).is_some());
    assert!(element(&rt, keys::LOADING).is_none());
}

#[test]
fn the_palette_entry_goes_to_the_same_place() {
    let mut rt = window(&["r1"]);
    rt.update(|s, _| s.run_palette("files"));
    settle(&mut rt);
    assert!(rt.state.app().state().files.shown);
    assert_eq!(requests(&rt), [FilesRequest::FetchPage { after: None }]);
}

#[test]
fn create_file_asks_the_app_layer_which_asks_the_server() {
    let mut rt = list();
    click(&mut rt, keys::CREATE);
    assert!(
        requests(&rt).contains(&FilesRequest::Create { title: None }),
        "{:?}",
        requests(&rt)
    );
}

#[test]
fn open_on_a_row_makes_the_shell_start_on_that_file_and_the_editor_comes_back() {
    let mut rt = list();
    click(&mut rt, &keys::row("open", "f_two"));
    let s = rt.state.app().state();
    assert!(!s.files.shown, "the page is gone");
    assert_eq!(s.files.current.as_deref(), Some("f_two"));
    assert_eq!(rt.state.file(), Some("f_two"));
    assert!(
        requests(&rt)
            .iter()
            .all(|r| !matches!(r, FilesRequest::Open { .. })),
        "the shell took the open for itself: no transport is asked"
    );
    assert!(element(&rt, keys::PAGE).is_none() && element(&rt, "right-card").is_some());
}

#[test]
fn the_question_names_the_file_and_the_delete_waits_for_the_answer() {
    let mut rt = list();
    click(&mut rt, &keys::row("delete", "f_one"));
    assert!(
        element(&rt, keys::QUESTION_YES).is_some(),
        "the dialog is up"
    );
    assert!(
        requests(&rt)
            .iter()
            .all(|r| !matches!(r, FilesRequest::Delete { .. })),
        "nothing was sent by the first press"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some(keys::QUESTION_CANCEL),
        "the safe answer has the focus"
    );
    press(&mut rt, Key::Escape);
    assert!(element(&rt, keys::QUESTION_YES).is_none());
    assert!(
        requests(&rt)
            .iter()
            .all(|r| !matches!(r, FilesRequest::Delete { .. }))
    );
    click(&mut rt, &keys::row("delete", "f_one"));
    click(&mut rt, keys::QUESTION_YES);
    assert!(
        requests(&rt).contains(&FilesRequest::Delete { id: "f_one".into() }),
        "{:?}",
        requests(&rt)
    );
}

#[test]
fn a_file_that_is_gone_is_said_on_the_page_and_the_list_is_read_again() {
    let mut rt = window(&["r1"]);
    act(
        &mut rt,
        vec![Action::Files {
            op: FilesOp::SetCurrent {
                id: Some("f_one".into()),
            },
        }],
    );
    act(
        &mut rt,
        vec![Action::Files {
            op: FilesOp::Deleted {},
        }],
    );
    assert!(element(&rt, keys::GONE).is_some(), "the page says it");
    assert!(requests(&rt).contains(&FilesRequest::FetchPage { after: None }));
    answer(&mut rt, two_files());
    assert!(element(&rt, &keys::row("open", "f_one")).is_some());
}

#[test]
fn the_draft_of_a_title_follows_the_row_being_renamed() {
    let mut rt = list();
    click(&mut rt, &keys::row("rename", "f_one"));
    assert_eq!(shown(&rt, keys::TITLE_FIELD), "Landing page");
    enter(&mut rt, keys::TITLE_FIELD, "Pricing");
    press(&mut rt, Key::Enter);
    assert!(
        requests(&rt).contains(&FilesRequest::Rename {
            id: "f_one".into(),
            title: Some("Pricing".into())
        }),
        "{:?}",
        requests(&rt)
    );
}
