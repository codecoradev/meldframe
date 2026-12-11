//! A file that was deleted and made again under the same name while this client held it (ADR-0029): the app layer restarts the replica
//! at the new file's floor by its own rule (`file_made_again.rs`), and tells the page, which says "This file changed under you; its history restarted." and offers the
//! list. This file holds only that presentation: the connection is not stopped, because the replica already follows the new file.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app::{
    Action, App, Connection, Effect, FileGone, FilesAnswer, FilesOp, FilesRequest, Frame, Wire,
};

mod common;
use common::doc;

const T0: u64 = 1_000;

fn live_at(seq: u64, current: Option<&str>) -> App {
    let mut app = App::new("user:me", "c0", 1, doc(), seq).unwrap();
    app.dispatch(Action::Start { now_ms: T0 });
    app.dispatch(Action::Connected { now_ms: T0 });
    app.dispatch(Action::Files {
        op: FilesOp::SetCurrent {
            id: current.map(str::to_owned),
        },
    });
    app.take_events();
    app
}

fn marker(app: &mut App, after_seq: u64, latest_seq: u64) -> Vec<Effect> {
    app.dispatch(Action::Frame {
        now_ms: T0 + 10,
        frame: Frame::Resync {
            after_seq,
            latest_seq,
        },
    })
}

fn list_reads(fx: &[Effect]) -> usize {
    fx.iter()
        .filter(|e| {
            matches!(
                e,
                Effect::Files {
                    request: FilesRequest::FetchPage { after: None }
                }
            )
        })
        .count()
}

#[test]
fn a_file_made_again_is_said_as_replaced_and_the_list_is_read() {
    let mut app = live_at(3, Some("f1"));
    let fx = marker(&mut app, 4, 6);
    let s = app.state();
    assert_eq!(s.files.gone, Some(FileGone::Replaced));
    assert!(s.files.shown, "the person is sent to the list");
    assert_eq!(list_reads(&fx), 1, "and the list is read again");
    assert_eq!(
        s.connection,
        Connection::Live,
        "the replica follows the new file by its own rule"
    );
    assert_eq!(s.confirmed_seq, 4);
}

#[test]
fn a_page_that_has_no_open_file_has_nothing_to_say_about_one() {
    let mut app = live_at(3, None);
    marker(&mut app, 4, 6);
    assert_eq!(app.state().files.gone, None);
    assert!(!app.state().files.shown);
}

#[test]
fn a_marker_that_is_not_a_new_file_says_nothing() {
    // A marker at or below the replica is the cut of a long replay, not a file made again.
    let mut app = live_at(3, Some("f1"));
    marker(&mut app, 2, 6);
    assert_eq!(app.state().files.gone, None);
    assert!(!app.state().files.shown);
}

#[test]
fn opening_the_file_again_is_the_shells_not_a_return_to_the_editor() {
    let mut app = live_at(3, Some("f1"));
    marker(&mut app, 4, 6);
    // The list the page reads lists the file (it exists: it was made again).
    app.dispatch(Action::Wire {
        wire: Wire::Files {
            answer: FilesAnswer::Page {
                after: None,
                status: 200,
                body: r#"{"files":[{"id":"f1","seq":6,"createdAt":1,"updatedAt":2}]}"#.into(),
            },
        },
    });
    // Open of the same file asks the shell to load it afresh: the editor under the note is the one the person has to leave.
    let fx = app.dispatch(Action::Files {
        op: FilesOp::Open { id: "f1".into() },
    });
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::Files {
            request: FilesRequest::Open { id }
        } if id == "f1"
    )));
}
