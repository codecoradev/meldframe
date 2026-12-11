//! An open file that is gone, at the app seam (ADR-0029, slice 2): deleted, or made again under the same id. The connection stops for good,
//! the edit and the selection are dropped, no op of the other file is applied, and the page is shown with the reason.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;
mod files_common;

use common::{Loopback, select};
use files_common::*;
use meldframe_app::{Action, Connection, Effect, FileGone, FilesOp, FilesRequest, Frame};
use meldframe_protocol::Command;

fn open_file() -> Loopback {
    let mut l = Loopback::live();
    op(
        &mut l,
        FilesOp::SetCurrent {
            id: Some("f1".into()),
        },
    );
    select(&mut l, "r1");
    l
}

#[test]
fn a_deleted_file_halts_the_connection_shows_the_page_and_reads_the_list() {
    let mut l = open_file();
    assert!(!l.app.state().files.shown);
    let fx = op(&mut l, FilesOp::Deleted {});
    let s = l.app.state();
    assert_eq!(s.files.gone, Some(FileGone::Deleted));
    assert!(s.files.shown);
    assert_eq!(s.connection, Connection::Halted);
    assert!(s.selection.is_empty(), "the file's state is dropped");
    assert_eq!(requests(&fx), [FilesRequest::FetchPage { after: None }]);
}

#[test]
fn a_gone_file_is_never_connected_to_again() {
    let mut l = open_file();
    op(&mut l, FilesOp::Deleted {});
    // The shell's backoff, a reconnect and a tick start nothing: no subscribe, no retry.
    for action in [
        Action::Disconnected {},
        Action::Reconnect { now_ms: 5 },
        Action::Tick { now_ms: 60_000 },
        Action::Start { now_ms: 7 },
    ] {
        let fx = l.app.dispatch(action);
        assert!(
            fx.iter()
                .all(|e| !matches!(e, Effect::Subscribe { .. } | Effect::Reconnect { .. })),
            "{fx:?}"
        );
    }
}

#[test]
fn ops_of_a_gone_file_are_not_applied_and_the_page_cannot_go_back() {
    let mut l = open_file();
    op(&mut l, FilesOp::Deleted {});
    let before = l.app.nodes().len();
    l.remote("agent:x", "k1", 1, Command::RemoveNode { id: "r1".into() });
    assert_eq!(l.app.nodes().len(), before, "a halted app applies nothing");
    op(&mut l, FilesOp::Hide {});
    assert!(l.app.state().files.shown, "there is no file to go back to");
}

#[test]
fn the_list_is_usable_while_the_open_file_is_gone() {
    let mut l = open_file();
    op(&mut l, FilesOp::Deleted {});
    page(&mut l, None, page_body(vec![file("other", None, 1)], None));
    assert_eq!(ids(&l), ["other"]);
    let fx = op(&mut l, FilesOp::Create { title: None });
    assert_eq!(requests(&fx), [FilesRequest::Create { title: None }]);
    // Opening the id of the file that was deleted and made again is a new open, not a return.
    op(&mut l, FilesOp::Refresh {});
    page(&mut l, None, page_body(vec![file("f1", None, 5)], None));
    let fx = op(&mut l, FilesOp::Open { id: "f1".into() });
    assert_eq!(requests(&fx), [FilesRequest::Open { id: "f1".into() }]);
}

#[test]
fn a_file_made_again_under_the_same_id_is_said_as_replaced() {
    let mut l = open_file();
    op(&mut l, FilesOp::Replaced {});
    let s = l.app.state();
    assert_eq!(s.files.gone, Some(FileGone::Replaced));
    assert!(s.files.shown);
    // The replica follows the new file by its own rule, so the connection is not stopped (`files_replaced.rs` has the marker).
    assert_eq!(s.connection, Connection::Live);
    assert!(s.selection.is_empty(), "what was open is let go");
}

#[test]
fn a_frame_after_the_file_was_gone_changes_nothing() {
    let mut l = open_file();
    op(&mut l, FilesOp::Deleted {});
    let fx = l.app.dispatch(Action::Frame {
        now_ms: 9,
        frame: Frame::Heartbeat {},
    });
    assert!(fx.is_empty());
}

#[test]
fn a_local_edit_after_the_file_was_deleted_sends_no_op() {
    // The server would make the file again from the first op it gets (a name that has no ops is empty, and a write creates it), so
    // an app that holds a deleted file must not send one. Positive control first: the same edits do send an op while the file is open.
    let edits = || {
        [
            Action::Move {
                id: "r1".into(),
                x: 3.0,
                y: 0.0,
            },
            Action::Delete {
                ids: vec!["r1".into()],
            },
            Action::Undo {},
        ]
    };
    let mut open = open_file();
    let sent_open = edits()
        .into_iter()
        .map(|a| open.app.dispatch(a))
        .any(|fx| fx.iter().any(|e| matches!(e, Effect::SendOps { .. })));
    assert!(sent_open, "the edits send an op while the file is open");

    let mut l = open_file();
    op(&mut l, FilesOp::Deleted {});
    for action in edits() {
        let fx = l.app.dispatch(action);
        assert!(
            fx.iter().all(|e| !matches!(e, Effect::SendOps { .. })),
            "an op was sent for a deleted file: {fx:?}"
        );
    }
}
