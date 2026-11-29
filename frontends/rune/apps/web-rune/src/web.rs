//! The browser half: `open` starts the shell on a scene, `open_live` on a file of the server the page came from, and every frame
//! the page draws publishes the element tree.
//!
//! The tree is the desktop shell's own dump ([`meldframe_desktop::tree`]) taken from the runtime that drew the frame, as JSON
//! text in `globalThis.__meldframeTree`. It is a hook for the smoke script (and any agent that drives the page): the page has no
//! other way to say what Rune drew into its canvas, and the accessibility mirror of the page is the toolkit's.

use crate::scene::state_from_scene;
use crate::target::target;
use meldframe_desktop::{State, spec, tree::tree_sized};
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

/// Start the shell on the scene `scene` holds (the text of a scene file). Fails, with the reason, when the text is not a scene.
#[wasm_bindgen]
pub fn open(scene: &str) -> Result<(), JsError> {
    let state = state_from_scene(scene).map_err(|e| JsError::new(&e))?;
    START.with(|s| *s.borrow_mut() = Some(state));
    App::new(spec(init))
        .on_frame_drawn(publish)
        .try_run()
        .map_err(|e| JsError::new(&format!("{e:?}")))
}

/// Start the shell on a file of the server the page came from: `file` and `actor` are the page address's (`null` is the default of
/// the desktop; a value that is not a name fails with the reason). The page holds no token: its own server adds it to every
/// request, so a page opened from a server that does not is refused by the server and the status says so. `actor` must be the
/// token's (see `target`): a different one leaves every op of the page unconfirmed.
#[wasm_bindgen]
pub fn open_live(file: Option<String>, actor: Option<String>) -> Result<(), JsError> {
    let target = target(file.as_deref(), actor.as_deref()).map_err(|e| JsError::new(&e))?;
    // No earlier page load of this actor used it: the keys and node ids of the app start with it.
    let session = (js_sys::Math::random() * 4_294_967_296.0) as u64;
    let app =
        App::new(spec(|| unreachable!("`init` below makes the state"))).on_frame_drawn(publish);
    let handle = app.handle();
    app.init(move || State::connect_web(&target.file, &target.actor, session, handle))
        .try_run()
        .map_err(|e| JsError::new(&format!("{e:?}")))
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
