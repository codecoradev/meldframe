//! Create, rename in place, delete and open at the app seam (ADR-0029, slice 2). A title the server would refuse is never sent, a row takes
//! one request at a time, and a delete is sent only after the question that names the file was confirmed.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;
mod files_common;

use common::{Loopback, refused};
use files_common::*;
use meldframe_app::{FilesAnswer, FilesOp, FilesRequest};
use serde_json::json;

fn two() -> Loopback {
    let mut l = Loopback::live();
    listed(
        &mut l,
        vec![file("b", Some("Second"), 2), file("a", None, 1)],
        None,
    );
    l
}

#[test]
fn create_asks_the_server_and_puts_the_new_file_first() {
    let mut l = two();
    let fx = op(&mut l, FilesOp::Create { title: None });
    assert_eq!(requests(&fx), [FilesRequest::Create { title: None }]);
    assert!(l.app.state().files.creating);
    // One at a time.
    assert!(requests(&op(&mut l, FilesOp::Create { title: None })).is_empty());
    assert_eq!(refused(&mut l), ["busy"]);
    answer(
        &mut l,
        FilesAnswer::Created {
            status: 201,
            body: json!({"file": file("f_new", None, 3)}).to_string(),
        },
    );
    assert_eq!(ids(&l), ["f_new", "b", "a"]);
    assert!(!l.app.state().files.creating);
}

#[test]
fn a_title_is_trimmed_and_one_the_server_would_refuse_is_never_sent() {
    let mut l = two();
    let fx = op(
        &mut l,
        FilesOp::Create {
            title: Some("  Landing  ".into()),
        },
    );
    assert_eq!(
        requests(&fx),
        [FilesRequest::Create {
            title: Some("Landing".into())
        }]
    );
    answer(
        &mut l,
        FilesAnswer::Created {
            status: 409,
            body: error_body("file_exists"),
        },
    );
    assert_eq!(l.app.state().files.refusal.as_deref(), Some("file_exists"));
    refused(&mut l);
    for bad in ["a\nb", "x\u{202e}y", "zero\u{200b}width", &"y".repeat(129)] {
        let fx = op(
            &mut l,
            FilesOp::Create {
                title: Some(bad.into()),
            },
        );
        assert!(requests(&fx).is_empty(), "{bad:?}");
        assert_eq!(refused(&mut l), ["invalid"], "{bad:?}");
        // The page says it, as it says the server's: the refusal is in the state a front end draws.
        assert_eq!(l.app.state().files.refusal.as_deref(), Some("invalid"));
        op(&mut l, FilesOp::Dismiss {});
        assert!(!l.app.state().files.creating);
    }
    // A title of white space is no title.
    let fx = op(
        &mut l,
        FilesOp::Create {
            title: Some("   ".into()),
        },
    );
    assert_eq!(requests(&fx), [FilesRequest::Create { title: None }]);
}

#[test]
fn a_create_that_is_refused_says_its_code_and_frees_the_button() {
    for code in [
        "files_full",
        "quota_ops_per_minute",
        "forbidden",
        "unavailable",
    ] {
        let mut l = two();
        op(&mut l, FilesOp::Create { title: None });
        answer(
            &mut l,
            FilesAnswer::Created {
                status: 409,
                body: error_body(code),
            },
        );
        let s = &l.app.state().files;
        assert_eq!(s.refusal.as_deref(), Some(code));
        assert!(!s.creating);
        assert_eq!(ids(&l), ["b", "a"]);
        assert_eq!(refused(&mut l), [code]);
        op(&mut l, FilesOp::Dismiss {});
        assert!(l.app.state().files.refusal.is_none());
    }
}

#[test]
fn rename_in_place_sends_the_title_and_takes_the_answers_row() {
    let mut l = two();
    op(&mut l, FilesOp::StartRename { id: "a".into() });
    assert_eq!(l.app.state().files.renaming.as_deref(), Some("a"));
    let fx = op(
        &mut l,
        FilesOp::Rename {
            id: "a".into(),
            title: Some(" Home ".into()),
        },
    );
    assert_eq!(
        requests(&fx),
        [FilesRequest::Rename {
            id: "a".into(),
            title: Some("Home".into())
        }]
    );
    assert!(rows(&l)[1].busy);
    // The commit that comes twice (Return, then blur) is one request and no refusal.
    assert!(
        requests(&op(
            &mut l,
            FilesOp::Rename {
                id: "a".into(),
                title: Some("Home".into())
            }
        ))
        .is_empty()
    );
    assert!(refused(&mut l).is_empty());
    answer(
        &mut l,
        FilesAnswer::Renamed {
            id: "a".into(),
            status: 200,
            body: json!({"file": file("a", Some("Home"), 1)}).to_string(),
        },
    );
    assert_eq!(rows(&l)[1].title.as_deref(), Some("Home"));
    assert!(!rows(&l)[1].busy);
    assert!(l.app.state().files.renaming.is_none());
}

#[test]
fn empty_text_clears_the_title_and_the_same_title_asks_nothing() {
    let mut l = two();
    let fx = op(
        &mut l,
        FilesOp::Rename {
            id: "b".into(),
            title: Some("  ".into()),
        },
    );
    assert_eq!(
        requests(&fx),
        [FilesRequest::Rename {
            id: "b".into(),
            title: None
        }]
    );
    answer(
        &mut l,
        FilesAnswer::Renamed {
            id: "b".into(),
            status: 200,
            body: json!({"file": file("b", None, 2)}).to_string(),
        },
    );
    assert_eq!(rows(&l)[0].title, None);
    // No title to no title, and a title to itself, change nothing.
    op(&mut l, FilesOp::StartRename { id: "b".into() });
    let fx = op(
        &mut l,
        FilesOp::Rename {
            id: "b".into(),
            title: None,
        },
    );
    assert!(requests(&fx).is_empty());
    assert!(l.app.state().files.renaming.is_none(), "the edit closes");
}

#[test]
fn a_bad_title_keeps_the_edit_open_and_sends_nothing() {
    let mut l = two();
    op(&mut l, FilesOp::StartRename { id: "a".into() });
    let fx = op(
        &mut l,
        FilesOp::Rename {
            id: "a".into(),
            title: Some("a\u{200b}b".into()),
        },
    );
    assert!(requests(&fx).is_empty());
    assert_eq!(refused(&mut l), ["invalid"]);
    assert_eq!(l.app.state().files.renaming.as_deref(), Some("a"));
    op(&mut l, FilesOp::CancelRename {});
    assert!(l.app.state().files.renaming.is_none());
}

#[test]
fn a_refused_rename_keeps_the_edit_and_a_missing_file_drops_its_row() {
    let mut l = two();
    op(&mut l, FilesOp::StartRename { id: "a".into() });
    op(
        &mut l,
        FilesOp::Rename {
            id: "a".into(),
            title: Some("X".into()),
        },
    );
    answer(
        &mut l,
        FilesAnswer::Renamed {
            id: "a".into(),
            status: 429,
            body: error_body("quota_ops_per_minute"),
        },
    );
    assert_eq!(
        l.app.state().files.refusal.as_deref(),
        Some("quota_ops_per_minute")
    );
    assert_eq!(l.app.state().files.renaming.as_deref(), Some("a"));
    assert!(!rows(&l)[1].busy);
    op(
        &mut l,
        FilesOp::Rename {
            id: "a".into(),
            title: Some("X".into()),
        },
    );
    answer(
        &mut l,
        FilesAnswer::Renamed {
            id: "a".into(),
            status: 404,
            body: error_body("not_found"),
        },
    );
    assert_eq!(ids(&l), ["b"]);
    assert!(l.app.state().files.renaming.is_none());
    assert_eq!(l.app.state().files.refusal.as_deref(), Some("not_found"));
}

#[test]
fn a_rename_or_a_question_of_an_unknown_file_is_not_found() {
    let mut l = two();
    for o in [
        FilesOp::StartRename { id: "zz".into() },
        FilesOp::Rename {
            id: "zz".into(),
            title: None,
        },
        FilesOp::AskDelete { id: "zz".into() },
        FilesOp::Open { id: "zz".into() },
    ] {
        assert!(requests(&op(&mut l, o)).is_empty());
        assert_eq!(refused(&mut l), ["not_found"]);
    }
}

#[test]
fn a_delete_is_sent_only_after_the_question_that_names_the_file_is_confirmed() {
    let mut l = two();
    // No question, no delete.
    let fx = op(&mut l, FilesOp::ConfirmDelete {});
    assert!(requests(&fx).is_empty());
    assert_eq!(refused(&mut l), ["not_allowed"]);
    let fx = op(&mut l, FilesOp::AskDelete { id: "b".into() });
    assert!(requests(&fx).is_empty(), "asking sends nothing");
    let q = l.app.state().files.asking.clone().unwrap();
    assert_eq!((q.id.as_str(), q.title.as_deref()), ("b", Some("Second")));
    // Cancel closes the question; confirming it then sends nothing.
    op(&mut l, FilesOp::CancelDelete {});
    assert!(l.app.state().files.asking.is_none());
    assert!(requests(&op(&mut l, FilesOp::ConfirmDelete {})).is_empty());
    op(&mut l, FilesOp::AskDelete { id: "b".into() });
    let fx = op(&mut l, FilesOp::ConfirmDelete {});
    assert_eq!(requests(&fx), [FilesRequest::Delete { id: "b".into() }]);
    assert!(l.app.state().files.asking.is_none());
    assert!(rows(&l)[0].busy, "the row takes no other request");
    // The row is busy: it cannot be asked about, and a second confirm has nothing to confirm.
    assert!(requests(&op(&mut l, FilesOp::AskDelete { id: "b".into() })).is_empty());
    answer(
        &mut l,
        FilesAnswer::Deleted {
            id: "b".into(),
            status: 200,
            body: json!({"id": "b", "ops": 3, "bytes": 90}).to_string(),
        },
    );
    assert_eq!(ids(&l), ["a"]);
}

#[test]
fn a_refused_delete_keeps_the_row_and_one_that_found_no_file_removes_it() {
    let mut l = two();
    op(&mut l, FilesOp::AskDelete { id: "b".into() });
    op(&mut l, FilesOp::ConfirmDelete {});
    answer(
        &mut l,
        FilesAnswer::Deleted {
            id: "b".into(),
            status: 403,
            body: error_body("forbidden"),
        },
    );
    assert_eq!(ids(&l), ["b", "a"]);
    assert!(!rows(&l)[0].busy);
    assert_eq!(l.app.state().files.refusal.as_deref(), Some("forbidden"));
    op(&mut l, FilesOp::AskDelete { id: "a".into() });
    op(&mut l, FilesOp::ConfirmDelete {});
    answer(
        &mut l,
        FilesAnswer::Deleted {
            id: "a".into(),
            status: 404,
            body: error_body("not_found"),
        },
    );
    assert_eq!(ids(&l), ["b"]);
    assert!(
        l.app.state().files.refusal.is_none(),
        "it is gone, which is what was asked"
    );
}

#[test]
fn opening_the_file_that_is_open_goes_back_to_the_editor_and_any_other_is_the_shells() {
    let mut l = two();
    op(
        &mut l,
        FilesOp::SetCurrent {
            id: Some("a".into()),
        },
    );
    assert!(rows(&l)[1].current && !rows(&l)[0].current);
    let fx = op(&mut l, FilesOp::Open { id: "a".into() });
    assert!(requests(&fx).is_empty());
    assert!(!l.app.state().files.shown);
    op(&mut l, FilesOp::Show {});
    let fx = op(&mut l, FilesOp::Open { id: "b".into() });
    assert_eq!(requests(&fx), [FilesRequest::Open { id: "b".into() }]);
    // The current mark follows a page that is read again.
    op(&mut l, FilesOp::Refresh {});
    page(&mut l, None, page_body(vec![file("a", None, 1)], None));
    assert!(rows(&l)[0].current);
}

#[test]
fn hide_goes_back_and_the_page_holds_the_plain_keys_while_it_shows() {
    let mut l = two();
    assert!(l.app.state().files.shown);
    // A page that started on the list has no editor to go back to: the step is refused and the page stays.
    op(&mut l, FilesOp::Hide {});
    assert!(l.app.state().files.shown);
    assert_eq!(refused(&mut l), ["not_allowed"]);
    op(
        &mut l,
        FilesOp::SetCurrent {
            id: Some("a".into()),
        },
    );
    op(&mut l, FilesOp::Hide {});
    assert!(!l.app.state().files.shown);
}

#[test]
fn the_answer_of_one_rename_does_not_close_the_edit_of_another_row() {
    for (status, body) in [
        (200, json!({"file": file("a", Some("Home"), 1)}).to_string()),
        (404, json!({"error": {"code": "not_found"}}).to_string()),
    ] {
        let mut l = two();
        op(&mut l, FilesOp::StartRename { id: "a".into() });
        op(
            &mut l,
            FilesOp::Rename {
                id: "a".into(),
                title: Some("Home".into()),
            },
        );
        // While that is out a person begins the edit of another row.
        op(&mut l, FilesOp::StartRename { id: "b".into() });
        assert_eq!(l.app.state().files.renaming.as_deref(), Some("b"));
        answer(
            &mut l,
            FilesAnswer::Renamed {
                id: "a".into(),
                status,
                body,
            },
        );
        assert_eq!(
            l.app.state().files.renaming.as_deref(),
            Some("b"),
            "the answer for row a (status {status}) left the edit of row b open"
        );
    }
    // The answer of the row that is being edited still closes it.
    let mut l = two();
    op(&mut l, FilesOp::StartRename { id: "a".into() });
    op(
        &mut l,
        FilesOp::Rename {
            id: "a".into(),
            title: Some("Home".into()),
        },
    );
    answer(
        &mut l,
        FilesAnswer::Renamed {
            id: "a".into(),
            status: 200,
            body: json!({"file": file("a", Some("Home"), 1)}).to_string(),
        },
    );
    assert!(l.app.state().files.renaming.is_none());
}
