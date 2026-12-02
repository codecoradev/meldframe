//! The calls of the browser's own I/O that the page and the checks make: save a file, copy text, copy a PNG, open a link.
//!
//! Each export is the bridge's adapter and nothing more (`meldframe-browser-io`). A shell that carries out an effect calls the
//! adapter itself; these exist so that the page, a Playwright check and a later effect carrier reach the same code. A copy
//! returns the browser's promise and makes the call at once, so it must be called from the person's input callback.

use js_sys::Promise;
use meldframe_browser_io::{Clipboard, Download, IoError, WebClipboard, WebDownload, open_checked};
use wasm_bindgen::prelude::*;

fn failed(error: IoError) -> JsError {
    JsError::new(match error {
        IoError::Unavailable => "there is no such thing in this browser",
        IoError::Refused(_) => "the name or the type was refused",
        IoError::LinkRefused(_) => "the address is not a link that may be opened",
        IoError::Browser => "the browser did not allow it",
    })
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

/// Open `url` in another tab (`noopener`, `noreferrer`) when it passes the rule of a link (`https`, a plain host, nothing a parser
/// could read two ways); fails, with fixed words that do not hold the address, when it does not. For a script of the page and the
/// checks: the shell opens links through the bridge's `Link`, made from constants, and never from text of a model.
#[wasm_bindgen]
pub fn io_open(url: &str) -> Result<(), JsError> {
    open_checked(url).map_err(failed)
}
