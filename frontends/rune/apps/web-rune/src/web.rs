//! The browser half: `open` starts the shell on a scene and every frame the page draws publishes the element tree.
//!
//! The tree is the desktop shell's own dump ([`meldframe_desktop::tree`]) taken from the runtime that drew the frame, as JSON
//! text in `globalThis.__meldframeTree`. It is a hook for the smoke script (and any agent that drives the page): the page has no
//! other way to say what Rune drew into its canvas, and the accessibility mirror of the page is the toolkit's.

use crate::scene::state_from_scene;
use meldframe_desktop::{State, entry_spec, tree::tree_sized};
use rune::{App, Runtime};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

thread_local! {
    /// The state `open` made, until the app takes it: an app spec takes its first state from a plain function.
    static START: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn init() -> State {
    START
        .with(|s| s.borrow_mut().take())
        .expect("open made the state before the app started")
}

/// Start the shell on the scene `scene` holds (the text of a scene file), on the editor root or, with `bar`, on the bar. Fails, with
/// the reason, when the text is not a scene.
#[wasm_bindgen]
pub fn open(scene: &str, bar: bool) -> Result<(), JsError> {
    let mut state = state_from_scene(scene).map_err(|e| JsError::new(&e))?;
    state.set_export_io(crate::export_io::web());
    START.with(|s| *s.borrow_mut() = Some(state));
    App::new(entry_spec(bar, init))
        .on_frame_drawn(publish)
        .try_run()
        .map_err(|e| JsError::new(&format!("{e:?}")))
}

/// [`publish`] for the live entry (`live.rs`), which draws the same dump.
pub(crate) fn publish_tree(rt: &Runtime<State>) {
    publish(rt);
}

/// Put the tree of the frame just drawn where the page can read it.
fn publish(rt: &Runtime<State>) {
    // The root element is the window: the page is as big as its viewport.
    let size = rt
        .elements()
        .first()
        .map_or((0.0, 0.0), |root| (root.rect[2], root.rect[3]));
    let text = tree_sized(rt, size).to_string();
    // A page that cannot take the property (a frozen global) has no hook, and the app does not need one.
    let _ = js_sys::Reflect::set(
        &js_sys::global(),
        &JsValue::from_str("__meldframeTree"),
        &JsValue::from_str(&text),
    );
}
