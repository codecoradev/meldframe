//! The shell's Space pan key (the canvas pan of the hand tool): a press sets the flag the pointer actions stamp, a release
//! clears it through the root's `on_key_up`, and the key itself never reaches the app layer. The rest of the key table is
//! `keys.rs`; this one is the shell's, and the tests drive it through the headless window as the keyboard does.

use meldframe_desktop::State;
use meldframe_desktop::keys::on_key;
use rune::{Key, KeyEvent, Tx};
use serde_json::json;

#[allow(dead_code)]
mod common;

fn nodes() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "f1", "type": "frame", "x": 0, "y": 0, "w": 400, "h": 300},
        {"id": "r1", "type": "rect", "parentId": "f1", "x": 20, "y": 20, "w": 50, "h": 40}
    ]))
    .expect("the nodes parse")
}

use meldframe_protocol::Node;

fn elsewhere() -> State {
    let mut s = State::with_nodes(nodes(), true);
    s.set_mac(false);
    s
}

#[test]
fn space_is_the_shells_pan_key_and_never_reaches_the_app_layer() {
    // The app layer's table has no row for a bare Space (the machine pans off `PointerInput::space`, which the canvas stamps from
    // the shell's flag), so `on_key` consumes it without dispatching, sets the flag, and `on_key_up` clears it. A held Space would
    // otherwise repeat into the app layer as key events nothing answers.
    let mut state = State::with_nodes(vec![], true);
    assert!(!state.space(), "Space starts up");
    assert!(
        on_key(
            &mut state,
            &KeyEvent::from(Key::Text(" ".into())),
            &mut Tx::default()
        ),
        "Space is consumed (it is the shell's)"
    );
    assert!(state.space(), "a press sets the flag");
    assert!(
        on_key(
            &mut state,
            &KeyEvent::from(Key::Text(" ".into())),
            &mut Tx::default()
        ),
        "a repeat is consumed too (a held Space repeats)"
    );
    assert!(state.space());
    assert!(
        meldframe_desktop::keys::on_key_up(
            &mut state,
            &KeyEvent::from(Key::Text(" ".into())),
            &mut Tx::default()
        ),
        "a Space release is the shell's"
    );
    assert!(!state.space(), "the release clears the flag");
    // A key that is not Space is not the shell's, and leaves the flag alone.
    assert!(
        !meldframe_desktop::keys::on_key_up(
            &mut state,
            &KeyEvent::from(Key::Text("j".into())),
            &mut Tx::default()
        ),
        "another key's release is not the shell's"
    );
    assert!(!state.space());
}

#[test]
fn a_space_release_through_the_window_clears_the_shell_flag() {
    // The release reaches the shell through the root's `on_key_up` handler (`El::on_key_up` on the mounted page), which a
    // release nothing else took reaches: the press goes through `AppSpec::on_key`, the release through the element tree.
    let mut rt = common::rig::runtime(elsewhere);
    rt.key(KeyEvent::from(Key::Text(" ".into())));
    rt.frame(0.0);
    rt.update(|s, _| assert!(s.space(), "the press set the flag through the window"));
    assert!(
        rt.key_up(KeyEvent::from(Key::Text(" ".into()))),
        "the release is taken by the shell's handler"
    );
    rt.frame(0.0);
    rt.update(|s, _| {
        assert!(
            !s.space(),
            "the release cleared the flag through the window"
        )
    });
    // A release of another key is not the shell's, and stays with whatever else wants it.
    rt.key(KeyEvent::from(Key::Text("j".into())));
    rt.frame(0.0);
    rt.update(|s, _| {
        assert!(
            !s.space(),
            "j's press is not the shell's and leaves the flag"
        )
    });
    assert!(
        rt.key_up(KeyEvent::from(Key::Text("j".into()))),
        "j's release is queued (a handler exists) but is not the shell's"
    );
    rt.frame(0.0);
    rt.update(|s, _| assert!(!s.space(), "j never touched the flag"));
}
