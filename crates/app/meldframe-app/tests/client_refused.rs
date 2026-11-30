//! The server turned this client away (E8.1.8, rule U5): a refused kind (`client_kind_refused`) or a build that is too old
//! (`client_too_old`) becomes app state with the server's English message made safe to show (rule U9), not a failure of one
//! request. The connection stops and does not retry, since only an update or a change of the server's list changes the answer.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app::answers::action_of;
use meldframe_app::{Action, App, Connection, Effect, Event, Frame};
use meldframe_app_model::Wire;
use serde_json::json;

mod common;
use common::{Out, app, ids};

const KIND_MESSAGE: &str = "this server does not accept desktop clients; it accepts: web, agent";
const OLD_MESSAGE: &str =
    "this desktop client is version 0.2.9 and this server needs 0.3.0 or newer; update the app";

fn body(code: &str, message: &str) -> String {
    json!({"error": {"code": code, "message": message, "retryable": false}}).to_string()
}

fn load_refused(status: u16, body: &str) -> Action {
    Action::Wire {
        wire: Wire::ConnectRefused {
            now_ms: 5,
            status,
            body: body.into(),
        },
    }
}

fn refusal(app: &App) -> Option<(String, String)> {
    app.state()
        .client_refusal
        .as_ref()
        .map(|r| (r.code.clone(), r.message.clone()))
}

fn started() -> App {
    let mut app = app();
    app.dispatch(Action::Start { now_ms: 0 });
    app.take_events();
    app
}

#[test]
fn a_refused_load_or_handshake_is_state_with_the_message_and_the_connection_stops() {
    for (code, message) in [
        ("client_kind_refused", KIND_MESSAGE),
        ("client_too_old", OLD_MESSAGE),
    ] {
        let mut app = started();
        let fx = app.dispatch(load_refused(403, &body(code, message)));
        assert_eq!(refusal(&app), Some((code.into(), message.into())), "{code}");
        assert_eq!(app.state().connection, Connection::Halted, "{code}");
        assert!(
            !fx.iter().any(|e| matches!(
                e,
                Effect::Reconnect { .. } | Effect::Subscribe { .. } | Effect::SendOps { .. }
            )),
            "{code}: a refused client does not try again: {fx:?}"
        );
        let events = app.take_events();
        assert!(
            events.contains(&Event::ClientRefused {}),
            "{code}: {events:?}"
        );
        assert!(
            !events.iter().any(|e| matches!(e, Event::Diverged {})),
            "{code}: this is not a divergence"
        );
    }
}

#[test]
fn a_refusal_closes_an_open_export_dialog_as_every_other_halt_does() {
    let mut app = started();
    app.dispatch(Action::Select {
        ids: ids(&["root"]),
    });
    app.dispatch(Action::OpenExport {});
    assert!(app.state().export.dialog.is_some(), "the dialog is open");
    app.take_events();
    app.dispatch(load_refused(403, &body("client_too_old", OLD_MESSAGE)));
    assert_eq!(app.state().connection, Connection::Halted);
    assert!(
        app.state().export.dialog.is_none(),
        "a halted app has no export dialog"
    );
}

#[test]
fn a_refused_op_over_rest_is_the_same_state_not_a_rejected_op() {
    let mut app = app();
    app.dispatch(Action::Connected { now_ms: 0 });
    app.take_events();
    let refused = Wire::OpRefused {
        now_ms: 9,
        key: "k1".into(),
        status: 403,
        body: body("client_too_old", OLD_MESSAGE),
    };
    assert_eq!(
        Out(action_of(refused.clone())),
        Out(Some(Action::Frame {
            now_ms: 9,
            frame: Frame::ClientRefused {
                code: "client_too_old".into(),
                message: OLD_MESSAGE.into()
            }
        }))
    );
    app.dispatch(Action::Wire { wire: refused });
    assert_eq!(
        refusal(&app),
        Some(("client_too_old".into(), OLD_MESSAGE.into()))
    );
    assert_eq!(app.state().connection, Connection::Halted);
    let events = app.take_events();
    assert!(
        !events.iter().any(|e| matches!(e, Event::OpRejected { .. })),
        "{events:?}"
    );
}

#[test]
fn the_message_is_made_safe_to_show_and_capped_once_here() {
    let hostile = format!(
        "update\u{202E}\u{200B} now\u{0}\u{7}\ttoday{}",
        " and again".repeat(100)
    );
    let mut app = started();
    app.dispatch(load_refused(403, &body("client_too_old", &hostile)));
    let (_, shown) = refusal(&app).unwrap();
    assert!(shown.starts_with("update now today"), "{shown:?}");
    assert!(
        !shown
            .chars()
            .any(|c| c.is_control() || c == '\u{202E}' || c == '\u{200B}'),
        "{shown:?}"
    );
    assert!(shown.chars().count() <= 256, "{}", shown.chars().count());
    // A message that is missing, not text, or nothing once made safe is empty: the front end words the code.
    for message in [
        json!(null),
        json!(5),
        json!("\u{200B}\u{202E}"),
        json!("   "),
    ] {
        let b = json!({"error": {"code": "client_kind_refused", "message": message}}).to_string();
        let mut app = started();
        app.dispatch(load_refused(403, &b));
        assert_eq!(
            refusal(&app),
            Some(("client_kind_refused".into(), String::new())),
            "{message}"
        );
    }
}

#[test]
fn an_answer_that_is_not_this_refusal_is_nothing() {
    for (status, text) in [
        (403, body("forbidden", "m")),
        (401, body("unauthenticated", "m")),
        (429, body("rate_limited", "m")),
        // The code under another status is not the server's refusal (a proxy's page, a gateway).
        (502, body("client_too_old", OLD_MESSAGE)),
        (200, body("client_too_old", OLD_MESSAGE)),
        (403, "<html>forbidden</html>".into()),
        (403, String::new()),
        (403, r#"{"error":{"code":5}}"#.into()),
        (403, r#"{"error":{"code":"Client_Too_Old"}}"#.into()),
    ] {
        let wire = Wire::ConnectRefused {
            now_ms: 5,
            status,
            body: text.clone(),
        };
        assert_eq!(Out(action_of(wire)), Out(None), "{status} {text}");
        let mut app = started();
        app.dispatch(load_refused(status, &text));
        assert_eq!(refusal(&app), None, "{status} {text}");
        assert_eq!(app.state().connection, Connection::Connecting);
    }
    // The other refusals of an op stay what they were.
    let other = Wire::OpRefused {
        now_ms: 9,
        key: "k1".into(),
        status: 403,
        body: body("forbidden", "m"),
    };
    assert!(matches!(
        action_of(other),
        Some(Action::Frame {
            frame: Frame::Rejected { .. },
            ..
        })
    ));
}

#[test]
fn after_a_refusal_nothing_is_sent_and_edits_are_dropped_but_the_view_still_works() {
    let mut app = started();
    app.dispatch(load_refused(
        403,
        &body("client_kind_refused", KIND_MESSAGE),
    ));
    app.take_events();
    for action in [
        Action::Reconnect { now_ms: 10 },
        Action::Tick { now_ms: 100_000 },
        Action::Disconnected {},
        Action::Connected { now_ms: 11 },
    ] {
        assert!(app.dispatch(action).is_empty());
        assert_eq!(app.state().connection, Connection::Halted);
    }
    assert!(app.state().client_refusal.is_some());
    // The view is the person's: a selection still works, an edit writes nothing.
    app.dispatch(Action::Select { ids: ids(&["r1"]) });
    assert_eq!(app.state().selection, ids(&["r1"]));
    let fx = app.dispatch(Action::Delete { ids: ids(&["r1"]) });
    assert!(fx.is_empty(), "{fx:?}");
    assert!(app.nodes().iter().any(|n| n.id == "r1"));
}

#[test]
fn a_reload_is_a_fresh_attempt_and_clears_the_refusal() {
    let mut app = started();
    app.dispatch(load_refused(403, &body("client_too_old", OLD_MESSAGE)));
    assert!(app.state().client_refusal.is_some());
    let fx = app.dispatch(Action::Reload {
        now_ms: 20,
        nodes: common::doc(),
        variables: Default::default(),
        seq: 0,
        applied: vec![],
    });
    assert_eq!(app.state().client_refusal, None);
    assert_eq!(app.state().connection, Connection::Connecting);
    assert!(
        fx.iter().any(|e| matches!(e, Effect::Subscribe { .. })),
        "{fx:?}"
    );
}

#[test]
fn the_state_shows_the_refusal_in_json_and_leaves_it_out_when_there_is_none() {
    let mut app = started();
    let v = serde_json::to_value(app.state()).unwrap();
    assert!(v.get("clientRefusal").is_none(), "{v}");
    app.dispatch(load_refused(403, &body("client_too_old", OLD_MESSAGE)));
    let v = serde_json::to_value(app.state()).unwrap();
    assert_eq!(
        v["clientRefusal"],
        json!({"code": "client_too_old", "message": OLD_MESSAGE})
    );
}
