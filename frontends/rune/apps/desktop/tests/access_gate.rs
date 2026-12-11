//! The way back to the sign-in (ADR-0022 slice 19b, E8.4.2): a person who was signed in and is not any more leaves the editor, so the
//! page can show its gate instead of an editor on a cookie that is dead. The shell only calls the hook its host gave it
//! (`State::set_on_signed_out`: the browser page loads itself again, and `web/boot.js` asks the server who is signed in); what ends a
//! sign-in, and when the app asks, are the app layer's (`access_session.rs` of `meldframe-app`). Headless, no browser, no server: the
//! answers are made up.

use meldframe_app::{AccessAnswer, AccessRequest, Action, Direction, Effect, Wire};
use meldframe_desktop::State;
use serde_json::json;
use std::cell::Cell;
use std::rc::Rc;

const PERSON: &str = "person:per_aaaaaaaaaaaaaaaaaaaa";

/// A state with a hook that counts its calls and keeps the last count of unsent ops it was told.
fn counted() -> (State, Rc<Cell<u32>>) {
    let (state, calls, _) = told(Vec::new());
    (state, calls)
}

/// The same over a file with these nodes, and the number the hook was told.
fn told(nodes: Vec<meldframe_protocol::Node>) -> (State, Rc<Cell<u32>>, Rc<Cell<usize>>) {
    let calls = Rc::new(Cell::new(0));
    let unsent = Rc::new(Cell::new(usize::MAX));
    let mut state = State::with_nodes(nodes, true);
    let (seen, said) = (Rc::clone(&calls), Rc::clone(&unsent));
    state.set_on_signed_out(move |n| {
        seen.set(seen.get() + 1);
        said.set(n);
    });
    (state, calls, unsent)
}

fn answer(state: &mut State, answer: AccessAnswer) {
    state.apply(Action::Wire {
        wire: Wire::Access { answer },
    });
}

fn session(state: &mut State, status: u16, actor: &str) {
    let body = if status == 200 {
        json!({"workspace": "ws_aaaaaaaaaaaaaaaaaaaa", "actor": actor, "tiers": ["read"]})
            .to_string()
    } else {
        String::new()
    };
    answer(
        state,
        AccessAnswer::Session {
            now_ms: 0,
            status,
            body,
        },
    );
}

fn asked_who(state: &State) -> usize {
    state
        .outbox()
        .iter()
        .filter(|e| {
            matches!(
                e,
                Effect::Access {
                    request: AccessRequest::FetchSession {}
                }
            )
        })
        .count()
}

#[test]
fn a_person_who_is_signed_out_by_a_401_leaves_the_editor_once() {
    let (mut state, calls) = counted();
    session(&mut state, 200, PERSON);
    assert_eq!(calls.get(), 0, "being signed in is not leaving");
    session(&mut state, 401, "");
    assert_eq!(calls.get(), 1);
    // the same answer again is not another departure
    session(&mut state, 401, "");
    assert_eq!(calls.get(), 1);
}

#[test]
fn sign_out_is_a_way_back_to_the_gate() {
    let (mut state, calls) = counted();
    session(&mut state, 200, PERSON);
    state.apply(Action::Access {
        op: meldframe_app::AccessOp::SignOut { all: false },
    });
    assert_eq!(calls.get(), 0, "the request is out, nothing has ended yet");
    answer(
        &mut state,
        AccessAnswer::SignOut {
            status: 204,
            body: String::new(),
        },
    );
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_connection_lost_while_signed_in_asks_the_server_and_a_401_is_the_way_back() {
    // The provider ended the sign-in and told no page: the socket is refused, which a browser reports as a plain loss.
    let (mut state, calls) = counted();
    session(&mut state, 200, PERSON);
    state.apply(Action::Disconnected {});
    assert_eq!(asked_who(&state), 1, "the question went to the transport");
    assert_eq!(
        calls.get(),
        0,
        "and nothing happens until the server answers"
    );
    session(&mut state, 401, "");
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_server_that_still_knows_the_person_keeps_the_editor() {
    let (mut state, calls) = counted();
    session(&mut state, 200, PERSON);
    state.apply(Action::Disconnected {});
    session(&mut state, 200, PERSON);
    assert_eq!(calls.get(), 0);
}

#[test]
fn a_page_that_never_knew_a_person_never_leaves() {
    // A development token is an agent; a server with no sign-in routes answers 404; a cookie that died between the gate and the app is
    // a 401 from the first answer. None of them is "was signed in", so none of them calls the hook (and none can loop: a page that
    // loads itself again and meets the same 401 would otherwise do it for ever).
    let (mut state, calls) = counted();
    session(&mut state, 200, "agent:dev");
    session(&mut state, 404, "");
    session(&mut state, 401, "");
    state.apply(Action::Disconnected {});
    assert_eq!(calls.get(), 0);
    assert_eq!(
        asked_who(&state),
        0,
        "and a lost connection asks nothing of it"
    );
}

fn one_rect() -> Vec<meldframe_protocol::Node> {
    serde_json::from_str(
        r##"[{"id": "r1", "type": "rect", "name": "Box", "x": 10, "y": 10, "w": 50, "h": 40, "fill": "#3366cc"}]"##,
    )
    .expect("the node parses")
}

#[test]
fn the_hook_is_told_how_many_ops_the_server_had_not_confirmed() {
    // An edit made while the connection is lost waits for the server; the sign-out that follows drops it with the page, and the page says so.
    let (mut state, calls, unsent) = told(one_rect());
    session(&mut state, 200, PERSON);
    state.apply(Action::Select {
        ids: vec!["r1".into()],
    });
    state.apply(Action::Disconnected {});
    for _ in 0..2 {
        state.apply(Action::Nudge {
            direction: Direction::Right,
            coarse: false,
        });
    }
    let waiting = state.app().state().pending.len();
    assert!(waiting > 0, "the edits are waiting for the server");
    session(&mut state, 401, "");
    assert_eq!(calls.get(), 1);
    assert_eq!(
        unsent.get(),
        waiting,
        "the hook hears the app layer's own count"
    );
}

#[test]
fn a_sign_out_with_nothing_waiting_says_zero() {
    let (mut state, calls, unsent) = told(one_rect());
    session(&mut state, 200, PERSON);
    session(&mut state, 401, "");
    assert_eq!(calls.get(), 1);
    assert_eq!(unsent.get(), 0);
}
