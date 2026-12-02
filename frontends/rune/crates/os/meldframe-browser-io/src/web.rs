//! The web adapters: the Rust side of `js/io.js`. Each call checks what it can in Rust and then makes one call into the glue,
//! straight from the call it was given, so a clipboard write is made in the person's input callback and not after an await.

use crate::traits::{Clipboard, Download, IoError, save_check};
use js_sys::Promise;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/js/io.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    fn save(bytes: &[u8], name: &str, mime: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = copyText)]
    fn copy_text(text: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(catch, js_name = copyImage)]
    fn copy_image(bytes: &[u8], mime: &str) -> Result<Promise, JsValue>;
}

/// Saves through a Blob and a click on a link with `download`.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebDownload;

impl Download for WebDownload {
    fn save(&self, name: &str, mime: &str, bytes: &[u8]) -> Result<(), IoError> {
        let (name, mime) = save_check(name, mime)?;
        save(bytes, name, mime).map_err(|_| IoError::Browser)
    }
}

/// Writes with `navigator.clipboard`: the promise it returns settles with the browser's answer (a refusal rejects it).
#[derive(Debug, Clone, Copy, Default)]
pub struct WebClipboard;

impl Clipboard for WebClipboard {
    type Done = Promise;
    fn copy_text(&self, text: &str) -> Result<Promise, IoError> {
        copy_text(text).map_err(|_| IoError::Browser)
    }
    fn copy_png(&self, png: &[u8]) -> Result<Promise, IoError> {
        copy_image(png, "image/png").map_err(|_| IoError::Browser)
    }
}
