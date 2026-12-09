//! The access screens hold the plain keys while they are open (ADR-0022, slice 18; the Rune front end draws them as dialogs): a control
//! inside the Connected agents screen or the Approvals screen is not the editor's page, so Delete, the arrows and the tool letters do
//! nothing to the selection behind it, and the command palette does not open over it. A front end can only say that a control has the
//! focus (`KeyFocus::Control`), so this is the app layer's rule, as it is for the manage view and the Import variables dialog
//! (`key_dialog_focus.rs`). With the screens closed the same keys are the editor's again.

#![cfg(feature = "access")]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod access_common;
mod common;

use access_common::{open_screen, sign_in};
use common::keys::{drain, exists, focused, key, live, nothing, press};
use common::{get, ids};
use meldframe_app::{
    AccessOp, AccessScreen, Action, KeyFocus, Modifiers, Overlay, OverlayOp, Tool,
};

const NONE: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
    meta: false,
};

fn selected() -> common::Loopback {
    let mut l = live();
    l.send(Action::Select { ids: ids(&["r1"]) });
    sign_in(&mut l);
    drain(&mut l);
    l
}

fn control(a: Action) -> Action {
    focused(a, KeyFocus::Control)
}

const SCREENS: [AccessScreen; 2] = [AccessScreen::Agents, AccessScreen::Approvals];

#[test]
fn delete_the_arrows_and_the_tool_letters_do_nothing_to_the_selection_behind_an_open_screen() {
    for screen in SCREENS {
        let mut l = selected();
        open_screen(&mut l, screen);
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
            nothing(&mut l, control(press(k, "", NONE)));
        }
        assert!(exists(&l, "r1"), "{screen:?}: the node is still there");
        assert_eq!(get(&l.app, "r1").x, x, "{screen:?}: and has not moved");
        assert_eq!(
            l.app.state().tool,
            Tool::Select,
            "{screen:?}: no tool was chosen"
        );
    }
}

#[test]
fn the_same_keys_are_the_editors_again_once_the_screen_closes() {
    for screen in SCREENS {
        let mut l = selected();
        open_screen(&mut l, screen);
        l.send(Action::Access {
            op: AccessOp::Hide { screen },
        });
        drain(&mut l);
        let x = get(&l.app, "r1").x;
        l.send(control(key("ArrowRight")));
        assert_eq!(
            get(&l.app, "r1").x,
            x + 1.0,
            "{screen:?}: an arrow moves the node"
        );
    }
}

#[test]
fn the_palette_does_not_open_over_an_open_screen_and_a_screen_that_opens_over_it_closes_it() {
    for screen in SCREENS {
        let mut l = selected();
        open_screen(&mut l, screen);
        l.send(Action::Overlay {
            op: OverlayOp::Open {
                overlay: Overlay::Palette,
            },
        });
        assert_eq!(
            l.app.state().overlay,
            None,
            "{screen:?}: the palette stays closed"
        );
        // The other order: the palette is open first.
        let mut l = selected();
        l.send(Action::Overlay {
            op: OverlayOp::Open {
                overlay: Overlay::Palette,
            },
        });
        open_screen(&mut l, screen);
        assert_eq!(
            l.app.state().overlay,
            None,
            "{screen:?}: the palette closes"
        );
    }
}
