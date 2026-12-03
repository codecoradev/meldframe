//! A control inside an open dialog is not the editor's page (`KeyFocus::Control` while the manage view, the Import variables dialog,
//! the Export variables dialog, the bind picker or an overlay is open; the question before a revert is in `confirm.rs`, and the
//! Export dialog opens only for a selected frame, so it is not one of the openers here): a front end can only say that a control has the focus, so the app layer decides, from its own state,
//! that the plain keys belong to the dialog and are not the editor's. Delete, the arrows and the tool letters then do nothing to the
//! selection behind the dialog; the same keys with the dialogs closed still do, and a combination with Ctrl or Command (undo) is the
//! editor's either way, as it is for a card of the layout.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;
use common::keys::*;
use common::*;
use meldframe_app::{Action, BindField, KeyFocus, ManageOp, Modifiers, Overlay, OverlayOp, Tool};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};

/// A live app with `r1` selected and the events taken.
fn selected() -> Loopback {
    let mut l = live();
    l.send(Action::Select { ids: ids(&["r1"]) });
    drain(&mut l);
    l
}

fn open_manage(l: &mut Loopback) {
    l.send(Action::Manage {
        op: ManageOp::Open {},
    });
}

fn open_import(l: &mut Loopback) {
    l.send(Action::OpenVariablesImport {});
}

fn open_picker(l: &mut Loopback) {
    l.send(Action::OpenPicker {
        id: "r1".into(),
        field: BindField::Opacity,
    });
}

fn open_palette(l: &mut Loopback) {
    l.send(Action::Overlay {
        op: OverlayOp::Open {
            overlay: Overlay::Palette,
        },
    });
}

/// What each way to open something that takes the keys does to a control that has the focus.
type Opener = (&'static str, fn(&mut Loopback));

fn open_variables_export(l: &mut Loopback) {
    l.send(Action::OpenVariablesExport {});
}

const OPENERS: [Opener; 5] = [
    ("the manage view", open_manage),
    ("the Import variables dialog", open_import),
    ("the Export variables dialog", open_variables_export),
    ("the bind picker", open_picker),
    ("the palette", open_palette),
];

fn control(a: Action) -> Action {
    focused(a, KeyFocus::Control)
}

#[test]
fn delete_the_arrows_and_the_tool_letters_do_nothing_to_the_selection_behind_an_open_dialog() {
    for (name, open) in OPENERS {
        let mut l = selected();
        open(&mut l);
        drain(&mut l);
        let x = get(&l.app, "r1").x;
        for k in [
            "Delete",
            "Backspace",
            "ArrowRight",
            "ArrowDown",
            "r",
            "f",
            "t",
        ] {
            nothing(&mut l, control(key(k)));
            nothing(&mut l, control(press(k, "", SHIFT)));
        }
        assert!(exists(&l, "r1"), "{name}: the node is still there");
        assert_eq!(get(&l.app, "r1").x, x, "{name}: and has not moved");
        assert_eq!(
            l.app.state().tool,
            Tool::Select,
            "{name}: no tool was chosen"
        );
        assert_eq!(l.app.state().selection, ids(&["r1"]), "{name}");
    }
}

#[test]
fn the_same_keys_with_the_dialogs_closed_are_the_editors_for_a_control() {
    let mut l = selected();
    let x = get(&l.app, "r1").x;
    l.send(control(key("ArrowRight")));
    assert_eq!(get(&l.app, "r1").x, x + 1.0, "an arrow moves the node");
    drain(&mut l);
    l.send(control(key("r")));
    assert_eq!(l.app.state().tool, Tool::Rectangle);
    l.send(control(key("Delete")));
    assert!(!exists(&l, "r1"), "Delete removes it");
}

#[test]
fn a_dialog_closed_again_gives_the_keys_back() {
    for (name, open) in OPENERS {
        let mut l = selected();
        open(&mut l);
        l.send(Action::Manage {
            op: ManageOp::Close {},
        });
        l.send(Action::CloseVariablesImport {});
        l.send(Action::CloseVariablesExport {});
        l.send(Action::ClosePicker {});
        l.send(Action::Overlay {
            op: OverlayOp::Close {
                overlay: Overlay::Palette,
            },
        });
        drain(&mut l);
        l.send(control(key("Delete")));
        assert!(!exists(&l, "r1"), "{name}: closed, Delete is the editor's");
    }
}

#[test]
fn undo_by_key_is_still_the_editors_with_a_dialog_open() {
    for (name, open) in OPENERS {
        let mut l = selected();
        l.send(Action::Move {
            id: "r1".into(),
            x: 40.0,
            y: 0.0,
        });
        open(&mut l);
        drain(&mut l);
        l.send(control(ctrl("z")));
        assert_ne!(get(&l.app, "r1").x, 40.0, "{name}: Ctrl+Z undid the move");
    }
}

#[test]
fn a_text_field_keeps_every_key_whether_or_not_a_dialog_is_open() {
    let mut l = selected();
    open_manage(&mut l);
    drain(&mut l);
    nothing(&mut l, focused(key("Delete"), KeyFocus::TextField));
    assert!(exists(&l, "r1"));
    // A field owns the combinations too (its own text undo), where a card lets them through: widening the rule from `Control` to
    // any focus other than the page would turn this into an undo of the document.
    l.send(Action::Move {
        id: "r1".into(),
        x: 40.0,
        y: 0.0,
    });
    drain(&mut l);
    nothing(&mut l, focused(ctrl("z"), KeyFocus::TextField));
    assert_eq!(
        get(&l.app, "r1").x,
        40.0,
        "Ctrl+Z in a field is the field's"
    );
}
