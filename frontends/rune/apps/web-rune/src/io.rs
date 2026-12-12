//! The calls of the browser's own I/O that the page and the checks make: save a file, copy text, copy a PNG, open a link.
//!
//! Each export is the bridge's adapter and nothing more (`meldframe-browser-io`), except that a link is decided first: `io_open`
//! goes through the app layer's link rule ([`crate::bridge`]) before the bridge sees it. A shell that carries out an effect calls the
//! adapter itself; these exist so that the page, a Playwright check and a later effect carrier reach the same code. A copy
//! returns the browser's promise and makes the call at once, so it must be called from the person's input callback.

use js_sys::Promise;
use meldframe_browser_io::{Clipboard, Download, IoError, WebClipboard, WebDownload};
use wasm_bindgen::prelude::*;

fn failed(error: IoError) -> JsError {
    JsError::new(crate::bridge::words_of(&error))
}

/// Save `bytes` as a file called `name` of the media type `mime`; fails, with fixed words, for a name or a type the rules refuse.
#[wasm_bindgen]
pub fn io_save(name: &str, mime: &str, bytes: &[u8]) -> Result<(), JsError> {
    WebDownload.save(name, mime, bytes).map_err(failed)
}

/// Put `text` on the clipboard: the promise settles with the browser's answer. Call it from an input callback.
#[wasm_bindgen]
pub fn io_copy_text(text: &str) -> Result<Promise, JsError> {
    WebClipboard.copy_text(text).map_err(failed)
}

/// Put a PNG on the clipboard as an image: the promise settles with the browser's answer. Call it from an input callback.
#[wasm_bindgen]
pub fn io_copy_png(png: &[u8]) -> Result<Promise, JsError> {
    WebClipboard.copy_png(png).map_err(failed)
}

/// Open `link` because someone activated it: the app layer's link rule decides with the page's own origin, and `source` says
/// where the text of the link came from, `model` or `person`. A link from a model is never opened, whatever it says; a link of the
/// page's own origin is gone to in this page; a link of another origin opens in another tab (`noopener`, `noreferrer`). Fails,
/// with fixed words that do not hold the link, when it is refused. Nothing calls this by itself: a link is opened only because a
/// person activated it, and the page makes no link from text that came from the app or from a model.
#[wasm_bindgen]
pub fn io_open(link: &str, source: &str) -> Result<(), JsError> {
    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    crate::bridge::open(link, &origin, source, &crate::bridge::Page)
        .map_err(|not_opened| JsError::new(not_opened.words()))
}
