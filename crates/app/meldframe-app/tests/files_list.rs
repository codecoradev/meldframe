//! The file list at the app seam (ADR-0029, slice 2): showing the page, the first page and the next, a refresh, an answer that is not the
//! server's, a `401`, and the text of a title made safe where it enters.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;
mod files_common;

use common::Loopback;
use files_common::*;
use meldframe_app::{FilesAnswer, FilesOp, FilesRequest};
use serde_json::json;

#[test]
fn showing_the_page_reads_the_first_page_once() {
    let mut l = Loopback::live();
    let fx = op(&mut l, FilesOp::Show {});
    assert_eq!(requests(&fx), [FilesRequest::FetchPage { after: None }]);
    let s = &l.app.state().files;
    assert!(s.shown && s.loading && !s.loaded);
    // A second show while the read is out asks nothing.
    assert!(requests(&op(&mut l, FilesOp::Show {})).is_empty());
    page(
        &mut l,
        None,
        page_body(vec![file("b", Some("Second"), 2), file("a", None, 1)], None),
    );
    let s = &l.app.state().files;
    assert!(s.loaded && !s.loading && !s.more && s.error.is_none());
    assert_eq!(ids(&l), ["b", "a"], "the server's order");
    assert_eq!(rows(&l)[0].title.as_deref(), Some("Second"));
    assert_eq!(rows(&l)[1].title, None);
}

#[test]
fn a_further_page_is_asked_at_the_cursor_and_appended_without_duplicates() {
    let mut l = Loopback::live();
    listed(
        &mut l,
        vec![file("c", None, 3), file("b", None, 2)],
        Some("1700:b"),
    );
    assert!(l.app.state().files.more);
    let fx = op(&mut l, FilesOp::LoadMore {});
    assert_eq!(
        requests(&fx),
        [FilesRequest::FetchPage {
            after: Some("1700:b".into())
        }]
    );
    // While it is out, nothing more is asked.
    assert!(requests(&op(&mut l, FilesOp::LoadMore {})).is_empty());
    page(
        &mut l,
        Some("1700:b"),
        page_body(vec![file("b", None, 2), file("a", None, 1)], None),
    );
    assert_eq!(ids(&l), ["c", "b", "a"]);
    assert!(!l.app.state().files.more);
    assert!(
        requests(&op(&mut l, FilesOp::LoadMore {})).is_empty(),
        "no cursor left"
    );
}

#[test]
fn a_refresh_drops_the_wait_for_a_further_page_and_the_late_page_is_ignored() {
    let mut l = Loopback::live();
    listed(&mut l, vec![file("c", None, 3)], Some("1700:c"));
    op(&mut l, FilesOp::LoadMore {});
    let fx = op(&mut l, FilesOp::Refresh {});
    assert_eq!(requests(&fx), [FilesRequest::FetchPage { after: None }]);
    // The answer of the old further page comes late: it is not mixed into the list.
    page(
        &mut l,
        Some("1700:c"),
        page_body(vec![file("old", None, 1)], None),
    );
    assert_eq!(ids(&l), ["c"]);
    page(
        &mut l,
        None,
        page_body(vec![file("d", None, 4), file("c", None, 3)], None),
    );
    assert_eq!(ids(&l), ["d", "c"]);
}

#[test]
fn an_answer_nobody_waits_for_changes_nothing() {
    let mut l = Loopback::live();
    let before = serde_json::to_value(&l.app.state().files).unwrap();
    page(&mut l, None, page_body(vec![file("a", None, 1)], None));
    assert_eq!(serde_json::to_value(&l.app.state().files).unwrap(), before);
}

#[test]
fn a_failed_read_keeps_the_rows_and_says_its_code() {
    let mut l = Loopback::live();
    listed(&mut l, vec![file("a", None, 1)], None);
    op(&mut l, FilesOp::Refresh {});
    answer(
        &mut l,
        FilesAnswer::Page {
            after: None,
            status: 503,
            body: error_body("unavailable"),
        },
    );
    let s = &l.app.state().files;
    assert_eq!(s.error.as_deref(), Some("unavailable"));
    assert_eq!(ids(&l), ["a"]);
    assert!(!s.loading && s.loaded);
    // Try again reads it, and a good answer clears the code.
    op(&mut l, FilesOp::Refresh {});
    page(
        &mut l,
        None,
        page_body(vec![file("a", None, 1), file("b", None, 2)], None),
    );
    assert!(l.app.state().files.error.is_none());
}

#[test]
fn a_body_that_is_not_the_servers_is_a_failed_read() {
    let bad = [
        "not json".to_string(),
        "[]".to_string(),
        json!({"files": "x"}).to_string(),
        json!({"files": [{"id": "a"}]}).to_string(),
        json!({"files": [{"id": "a/b", "title": null, "seq": 1, "createdAt": 1, "updatedAt": 1}]}).to_string(),
        json!({"files": [{"id": "a", "title": 5, "seq": 1, "createdAt": 1, "updatedAt": 1}]}).to_string(),
        json!({"files": [{"id": "a", "title": null, "seq": -1, "createdAt": 1, "updatedAt": 1}]}).to_string(),
        json!({"files": [], "next": 7}).to_string(),
        json!({"files": [{"id": "a\u{202e}", "title": null, "seq": 1, "createdAt": 1, "updatedAt": 1}]}).to_string(),
    ];
    for body in bad {
        let mut l = Loopback::live();
        op(&mut l, FilesOp::Show {});
        page(&mut l, None, body.clone());
        let s = &l.app.state().files;
        assert_eq!(s.error.as_deref(), Some("unavailable"), "{body}");
        assert!(s.rows.is_empty() && !s.loaded, "{body}");
    }
}

#[test]
fn a_401_drops_the_list_and_says_nobody_is_signed_in() {
    let mut l = Loopback::live();
    listed(&mut l, vec![file("a", None, 1)], Some("x:a"));
    op(&mut l, FilesOp::AskDelete { id: "a".into() });
    op(&mut l, FilesOp::Refresh {});
    answer(
        &mut l,
        FilesAnswer::Page {
            after: None,
            status: 401,
            body: error_body("unauthenticated"),
        },
    );
    let s = &l.app.state().files;
    assert!(s.rows.is_empty() && !s.loaded && !s.more && s.asking.is_none());
    assert_eq!(s.error.as_deref(), Some("unauthenticated"));
}

#[test]
fn a_title_and_an_id_are_made_safe_and_capped_where_they_enter() {
    let mut l = Loopback::live();
    let long = "x".repeat(400);
    listed(
        &mut l,
        vec![
            file("a", Some("Home\u{202e}page\u{200b}"), 1),
            file("b", Some(&long), 2),
            file("c", Some("\u{200b}"), 3),
            file("d", Some("emoji \u{1f300}"), 4),
        ],
        None,
    );
    let rows = rows(&l);
    assert_eq!(rows[0].title.as_deref(), Some("Homepage"));
    assert!(rows[1].title.as_deref().unwrap().chars().count() <= 128);
    assert_eq!(rows[2].title, None, "only hidden characters: no title");
    assert_eq!(rows[3].title.as_deref(), Some("emoji \u{1f300}"));
}

#[test]
fn at_most_five_hundred_rows_are_held() {
    let mut l = Loopback::live();
    let first: Vec<_> = (0..100).map(|i| file(&format!("a{i}"), None, i)).collect();
    listed(&mut l, first, Some("c:a99"));
    for page_no in 1..7u64 {
        op(&mut l, FilesOp::LoadMore {});
        let cursor = l.app.state().files.cursor.clone().unwrap();
        let rows: Vec<_> = (0..100)
            .map(|i| file(&format!("p{page_no}-{i}"), None, i))
            .collect();
        page(&mut l, Some(&cursor), page_body(rows, Some("c:next")));
    }
    assert_eq!(rows(&l).len(), meldframe_app_files::MAX_ROWS);
}
