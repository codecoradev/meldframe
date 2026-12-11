//! The command keys of the native shell (E8.3.10): a key pressed in the window reaches the app layer as `Action::Key` with the key,
//! the physical code and the modifiers, with Command in place of Control where the platform is a Mac. Every key of the table that
//! the app layer answers is pressed through the Rune runtime (a real key event, with the physical code where the table asks for
//! one) and what the shell's app layer comes to is compared with what an app layer built beside it comes to for the key input the
//! test writes itself. Headless, on Linux: no macOS window and no native keyboard were used.

use meldframe_app::keys::{Held, Makes, TABLE};
use meldframe_app::{Action, App, Event, KeyFocus, KeyInput, Modifiers, Overlay, OverlayOp, Tool};
use meldframe_desktop::State;
use meldframe_desktop::keys::on_key;
use meldframe_protocol::Node;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode, Runtime, Tx};
use serde_json::json;

#[allow(dead_code)]
mod common;

fn nodes() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "f1", "type": "frame", "x": 0, "y": 0, "w": 400, "h": 300},
        {"id": "r1", "type": "rect", "parentId": "f1", "x": 20, "y": 20, "w": 50, "h": 40},
        {"id": "t1", "type": "text", "parentId": "f1", "x": 100, "y": 20, "w": 120, "h": 24, "text": "Hello"}
    ]))
    .expect("the nodes parse")
}

fn on_a_mac() -> State {
    let mut s = State::with_nodes(nodes(), true);
    s.set_mac(true);
    s
}

fn elsewhere() -> State {
    let mut s = State::with_nodes(nodes(), true);
    s.set_mac(false);
    s
}

/// What a row needs to be true before its key does something: the state, as actions.
fn setup(makes: Makes) -> Vec<Action> {
    let select = |id: &str| Action::Select {
        ids: vec![id.to_owned()],
    };
    let nudge = Action::Nudge {
        direction: meldframe_app::Direction::Right,
        coarse: false,
    };
    let tool = |tool| Action::SetTool { tool };
    match makes {
        // The key makes the tool that is already the tool no change, so another one is the tool first.
        Makes::SetTool(Tool::Select) => vec![tool(Tool::Rectangle)],
        Makes::SetTool(_) => vec![],
        Makes::Undo => vec![select("r1"), nudge],
        Makes::Redo => vec![select("r1"), nudge, Action::Undo {}],
        Makes::DeleteSelection | Makes::Nudge(..) => vec![select("r1")],
        Makes::BeginTextEdit => vec![select("t1")],
        Makes::Cancel => vec![Action::Overlay {
            op: OverlayOp::Open {
                overlay: Overlay::Palette,
            },
        }],
        _ => vec![],
    }
}

/// The Rune key event and the physical key a combo is pressed with, and the key input the app layer is told.
struct Press {
    event: KeyEvent,
    physical: Option<PhysicalKeyCode>,
    input: KeyInput,
}

fn named(key: &str) -> Option<Key> {
    Some(match key {
        "Enter" => Key::Enter,
        "Escape" => Key::Escape,
        "Delete" => Key::Delete,
        "Backspace" => Key::Backspace,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        _ => return None,
    })
}

fn physical(code: &str) -> Option<PhysicalKeyCode> {
    match code {
        "Digit1" => Some(PhysicalKeyCode::Digit1),
        "Digit2" => Some(PhysicalKeyCode::Digit2),
        _ => None,
    }
}

fn presses(mac: bool) -> Vec<(String, Makes, Press)> {
    let held = |h: Held| match h {
        Held::Not => vec![false],
        Held::Yes => vec![true],
        Held::Either => vec![false, true],
    };
    let mut out = Vec::new();
    for row in TABLE.iter().flat_map(|g| g.rows) {
        for b in row.bindings.iter().filter(|b| b.makes != Makes::Host) {
            let c = b.combo;
            for alt in held(c.alt) {
                for shift in held(c.shift) {
                    // What the key types: with Shift a sign has its shifted character, a letter is the capital.
                    let typed = match (c.typed, c.code, shift) {
                        (Some(t), _, true) => t.to_owned(),
                        (_, _, true) if c.key.len() == 1 => c.key.to_uppercase(),
                        _ => c.key.to_lowercase(),
                    };
                    let (text, key) = match named(c.key) {
                        Some(k) => (c.key.to_owned(), k),
                        None if c.command => (
                            c.key.to_lowercase(),
                            Key::Command(c.key.to_lowercase().chars().next().unwrap()),
                        ),
                        None => (typed.clone(), Key::Text(typed)),
                    };
                    let mods = Mods {
                        shift,
                        alt,
                        cmd: c.command,
                        ctrl: c.command && !mac,
                        logo: c.command && mac,
                    };
                    let modifiers = Modifiers {
                        ctrl: c.command && !mac,
                        meta: c.command && mac,
                        alt,
                        shift,
                    };
                    let code = c.code.unwrap_or_default().to_owned();
                    out.push((
                        format!("{} {:?} alt={alt} shift={shift} mac={mac}", row.id, c.key),
                        b.makes,
                        Press {
                            event: KeyEvent { key, mods },
                            physical: physical(&code),
                            input: KeyInput {
                                key: text,
                                code,
                                modifiers,
                                repeat: false,
                                composing: false,
                                focus: KeyFocus::Page,
                            },
                        },
                    ));
                }
            }
        }
    }
    out
}

fn press(rt: &mut Runtime<State>, p: &Press) {
    match p.physical {
        Some(code) => rt.key_with(p.event.clone(), code, None),
        None => rt.key(p.event.clone()),
    }
    rt.frame(0.0);
}

/// The app layer beside the shell: the same file, the same set-up, told the key input directly.
fn twin(viewport: (f32, f32), makes: Makes, input: KeyInput) -> (App, bool) {
    let mut app = App::new("user:desktop", "desktop", 1, nodes(), 0).expect("loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    // The shell's canvas tells the app layer its size once it is laid out.
    app.dispatch(canvas_ui_rune::viewport(viewport.0, viewport.1));
    for a in setup(makes) {
        app.dispatch(a);
    }
    app.take_events();
    app.dispatch(Action::Key { input });
    let handled = app
        .take_events()
        .iter()
        .any(|e| matches!(e, Event::KeyHandled {}));
    (app, handled)
}

fn run(mac: bool) {
    let make: fn() -> State = if mac { on_a_mac } else { elsewhere };
    let all = presses(mac);
    assert!(all.len() > 40, "{} presses", all.len());
    for (name, makes, p) in all {
        let mut rt = common::rig::runtime(make);
        common::rig::act(&mut rt, setup(makes));
        press(&mut rt, &p);
        let v = common::rig::app(&rt).state().viewport;
        let (twin, handled) = twin((v.w as f32, v.h as f32), makes, p.input.clone());
        assert!(handled, "{name}: the key does something in the app layer");
        assert!(
            common::rig::app(&rt).state() == twin.state(),
            "{name}: the shell and the app layer told the key directly agree"
        );
        assert_eq!(
            serde_json::to_value(common::rig::app(&rt).nodes()).unwrap(),
            serde_json::to_value(twin.nodes()).unwrap(),
            "{name}: and so do the nodes"
        );
    }
}

#[test]
fn every_key_of_the_table_that_the_app_answers_works_through_the_window_with_control() {
    run(false);
}

#[test]
fn every_key_of_the_table_that_the_app_answers_works_through_the_window_with_command_on_a_mac() {
    run(true);
}

#[test]
fn a_key_with_no_row_changes_nothing_and_a_key_the_window_has_no_name_for_is_not_sent() {
    let mut rt = common::rig::runtime(elsewhere);
    let before = common::rig::app(&rt).state().clone();
    for ev in [
        KeyEvent::from(Key::Text("q".into())),
        KeyEvent::from(Key::Tab),
        KeyEvent::from(Key::Function(5)),
    ] {
        rt.key(ev);
        rt.frame(0.0);
    }
    assert_eq!(common::rig::app(&rt).state(), &before);
}

// What the app layer is told, field by field (the table cannot see Command against Control: the app layer takes either).

#[test]
fn command_is_sent_as_meta_on_a_mac_and_control_as_ctrl_elsewhere() {
    use meldframe_desktop::keys::input;
    let cmd = |logo: bool, ctrl: bool| Mods {
        cmd: true,
        logo,
        ctrl,
        ..Mods::default()
    };
    let z = |mods| KeyEvent {
        key: Key::Command('z'),
        mods,
    };
    // A Mac: Command is `cmd` and the logo key; the Control key beside it stays Control.
    let mac = input(&z(cmd(true, false)), None, false, true, KeyFocus::Page).unwrap();
    assert_eq!((mac.modifiers.meta, mac.modifiers.ctrl), (true, false));
    let mac_ctrl = input(
        &z(Mods {
            ctrl: true,
            ..Mods::default()
        }),
        None,
        false,
        true,
        KeyFocus::Page,
    )
    .unwrap();
    assert_eq!(
        (mac_ctrl.modifiers.meta, mac_ctrl.modifiers.ctrl),
        (false, true)
    );
    // Elsewhere: Control is `cmd` and `ctrl`.
    let other = input(&z(cmd(false, true)), None, false, false, KeyFocus::Page).unwrap();
    assert_eq!((other.modifiers.meta, other.modifiers.ctrl), (false, true));
    // Option and Shift are carried as they are, and so are the key, the repeat and the focus.
    let e = KeyEvent {
        key: Key::Text("¡".into()),
        mods: Mods {
            alt: true,
            shift: true,
            ..Mods::default()
        },
    };
    let k = input(
        &e,
        Some(PhysicalKeyCode::Digit1),
        true,
        true,
        KeyFocus::Region,
    )
    .unwrap();
    assert_eq!(
        (
            k.key.as_str(),
            k.code.as_str(),
            k.modifiers.alt,
            k.modifiers.shift,
            k.repeat,
            k.focus
        ),
        ("¡", "Digit1", true, true, true, KeyFocus::Region)
    );
    assert!(
        input(
            &KeyEvent::from(Key::Tab),
            None,
            false,
            false,
            KeyFocus::Page
        )
        .is_none()
    );
}

fn held(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.physical_key_input(
        rune::PhysicalInput::Key {
            key: PhysicalKeyCode::KeyZ,
            mods,
            pressed: true,
            repeat: true,
            text: None,
            consumed_mods: Default::default(),
        },
        KeyEvent { key, mods },
        None,
    );
    rt.frame(0.0);
}

#[test]
fn a_held_key_is_not_an_editor_key_for_undo_and_the_zoom_keys_repeat() {
    let mut rt = common::rig::runtime(elsewhere);
    let select = |id: &str| Action::Select {
        ids: vec![id.to_owned()],
    };
    let nudge = |d| Action::Nudge {
        direction: d,
        coarse: false,
    };
    use meldframe_app::Direction::{Left, Right};
    common::rig::act(&mut rt, vec![select("r1"), nudge(Right), nudge(Left)]);
    assert_eq!(common::rig::app(&rt).state().history.undo_steps, 2);
    let ctrl = Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    };
    held(&mut rt, Key::Command('z'), ctrl);
    assert_eq!(
        common::rig::app(&rt).state().history.undo_steps,
        2,
        "a held Ctrl+Z does not undo a step for each repeat"
    );
    let zoom = common::rig::app(&rt).state().camera.zoom;
    held(&mut rt, Key::Text("=".into()), Mods::default());
    assert!(
        common::rig::app(&rt).state().camera.zoom > zoom,
        "a held = zooms on"
    );
}

#[test]
fn the_focus_decides_which_keys_are_the_editors_a_control_keeps_enter_and_a_card_the_plain_keys() {
    let tab = |rt: &mut Runtime<State>| {
        rt.key(KeyEvent::from(Key::Tab));
        rt.frame(0.0);
    };
    // Enter on the selected text begins its edit with nothing focused; with the Move button focused it is the button's.
    let mut rt = common::rig::runtime(elsewhere);
    common::rig::act(
        &mut rt,
        vec![Action::Select {
            ids: vec!["t1".into()],
        }],
    );
    tab(&mut rt);
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.0);
    assert!(
        common::rig::app(&rt).state().text_edit.is_none(),
        "Enter is the button's"
    );
    // An arrow with the button focused is still the editor's.
    let before = common::rig::app(&rt).nodes().to_vec();
    rt.key(KeyEvent::from(Key::Right));
    rt.frame(0.0);
    assert_ne!(
        serde_json::to_value(common::rig::app(&rt).nodes()).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "an arrow moves the selection while a button has the focus"
    );
    // While an overlay is open the card keeps the plain keys: a tool letter is not the editor's.
    let mut rt = common::rig::runtime(elsewhere);
    common::rig::act(
        &mut rt,
        vec![
            Action::Select {
                ids: vec!["r1".into()],
            },
            Action::Overlay {
                op: OverlayOp::Open {
                    overlay: Overlay::Help,
                },
            },
        ],
    );
    tab(&mut rt);
    rt.key(KeyEvent::from(Key::Text("r".into())));
    rt.frame(0.0);
    assert_eq!(
        common::rig::app(&rt).state().tool,
        Tool::Select,
        "a plain key stays with the card"
    );
}

#[test]
fn the_window_consumes_a_key_only_when_the_app_layer_marked_it_as_the_editors() {
    // `on_key` itself is called, the function Rune runs (`AppSpec::on_key`), with a `Tx` that has no focus and no physical key (the
    // page has the focus). It consumes a key when the app layer raised `Event::KeyHandled`, not when it merely raised an event: an
    // arrow that the file refuses (a step past the limit of a coordinate) raises `Event::Refused` and moves nothing, so it goes on to
    // whatever else answers it, as an arrow that moves nothing does. What Rune does with an unconsumed key is Rune's, not tested here.
    let edge: Vec<Node> = serde_json::from_value(json!([
        {"id": "f1", "type": "frame", "x": 0, "y": 0, "w": 400, "h": 300},
        {"id": "far", "type": "rect", "parentId": "f1", "x": 1000000, "y": 20, "w": 50, "h": 40},
        {"id": "r1", "type": "rect", "parentId": "f1", "x": 20, "y": 20, "w": 50, "h": 40}
    ]))
    .expect("the nodes parse");
    let press = |state: &mut State, selected: Option<&str>, key: Key| {
        state.act(Action::Select {
            ids: selected.map(str::to_owned).into_iter().collect(),
        });
        let dump = |s: &State| serde_json::to_value(s.app().nodes()).unwrap();
        let before = dump(state);
        let consumed = on_key(state, &KeyEvent::from(key), &mut Tx::default());
        (consumed, dump(state) != before)
    };
    let mut state = State::with_nodes(edge, true);
    assert_eq!(
        press(&mut state, Some("r1"), Key::Right),
        (true, true),
        "an arrow that moves the selection is consumed"
    );
    assert_eq!(
        press(&mut state, Some("far"), Key::Right),
        (false, false),
        "an arrow the file refuses moves nothing and is not consumed"
    );
    assert_eq!(
        press(&mut state, Some("r1"), Key::Text("j".into())),
        (false, false),
        "a key with no row is not consumed"
    );
}

#[test]
fn the_primary_modifier_alone_is_command_on_a_mac_and_control_elsewhere() {
    use meldframe_desktop::keys::modifiers;
    // Rune reports the primary modifier as `cmd`, with `ctrl` or `logo` beside it where the platform sets them; the app layer must
    // read `cmd` by itself too (a platform or a runtime that sets only that one).
    let only = Mods {
        cmd: true,
        ..Mods::default()
    };
    let mac = modifiers(only, true);
    assert_eq!(
        (mac.meta, mac.ctrl),
        (true, false),
        "a Mac: Command is meta"
    );
    let other = modifiers(only, false);
    assert_eq!(
        (other.meta, other.ctrl),
        (false, true),
        "elsewhere: it is Control"
    );
    // And no modifier is not the command key on either.
    for on_a_mac in [true, false] {
        let none = modifiers(Mods::default(), on_a_mac);
        assert_eq!((none.meta, none.ctrl), (false, false));
    }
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
