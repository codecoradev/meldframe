//! The refusal of the client itself through the harness (E8.1.8, rule U5): the shell of a second front end hands the status and
//! the text of a refused handshake to the app layer as `Action::Wire` and reads the reason from the state. The rule is the app's
//! (`meldframe-app`, `tests/client_refused.rs`); this test is that a shell needs nothing but the answer to meet it.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;
use common::{files, node};
use meldframe_headless::run;

/// The steps: open a file, hand the app the answer of a refused handshake as the shell would, and read the state.
const SCRIPT: &str = r#"
# The server turns this client away (E8.1.8, rule U5): a refused kind and a build that is too old reach the app layer as the
# raw answer of the load or the handshake, and come out as state with the server's message made safe to show. The connection
# halts, so the shell is asked to open nothing again, and an edit changes nothing.
open nodes.json
expect state /connection {"type":"live"}

# The handshake of the live socket answered 403 with the server's body: the shell passes the status and the text through.
action {"type":"wire","wire":{"kind":"connectRefused","nowMs":5,"status":403,"body":"{\"error\":{\"code\":\"client_too_old\",\"message\":\"this desktop client is version 0.2.9 and this server needs 0.3.0 or newer; update the app\\u202e\\u200b\",\"retryable\":false}}"}}
expect state /clientRefusal/code "client_too_old"
expect state /clientRefusal/message "this desktop client is version 0.2.9 and this server needs 0.3.0 or newer; update the app"
expect state /connection {"type":"halted"}
expect clean

# Halted: an edit writes nothing and no effect goes out.
select r1
moveby 10 10
expect state /history/undoSteps 0
"#;

#[test]
fn a_refused_handshake_is_state_with_a_safe_message_and_the_connection_stops() {
    let r = run(SCRIPT, &files, true);
    assert_eq!(r.failure, None, "{}", r.out);
    // Data for the front end, not a refusal of an action: no `Event::Refused` came out of any step.
    assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    assert!(
        r.out.contains("events: connectionChanged clientRefused"),
        "{}",
        r.out
    );
    // The edit after the refusal wrote nothing: the rectangle is where it was.
    let before = node(&run("open nodes.json", &files, true), "r1");
    assert_eq!(node(&r, "r1"), before);
}

#[test]
fn the_same_edit_moves_the_rectangle_when_the_client_was_not_refused() {
    // The control of the test above: it only means something if this edit does change `r1`.
    let r = run("open nodes.json\nselect r1\nmoveby 10 10", &files, true);
    assert_eq!(r.failure, None, "{}", r.out);
    let before = node(&run("open nodes.json", &files, true), "r1");
    assert_ne!(node(&r, "r1"), before);
}

#[test]
fn a_kind_the_server_does_not_accept_reads_the_same_way() {
    let kind = SCRIPT
        .replace("client_too_old", "client_kind_refused")
        .replace(
            "this desktop client is version 0.2.9 and this server needs 0.3.0 or newer; update the app",
            "this server does not accept desktop clients; it accepts: web, agent",
        );
    let r = run(&kind, &files, true);
    assert_eq!(r.failure, None, "{}", r.out);
}
