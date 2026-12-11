//! The web adapters: the Rust side of `js/io.js`. Each call checks what it can in Rust and then makes one call into the glue,
//! straight from the call it was given, so a clipboard write is made in the person's input callback and not after an await.

use crate::intake::{MAX_UPLOAD_BYTES, Refusal, check_read};
use crate::link::Link;
use crate::traits::{Clipboard, Download, IoError, Opener, save_check};
use js_sys::{Promise, Uint8Array};
use meldframe_text::check_url;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(module = "/js/io.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    fn save(bytes: &[u8], name: &str, mime: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = copyText)]
    fn copy_text(text: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(catch, js_name = copyImage)]
    fn copy_image(bytes: &[u8], mime: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(catch, js_name = open)]
    fn open_tab(url: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = read)]
    fn read_file(file: &JsValue, limit: f64) -> Result<Promise, JsValue>;
}

/// The bytes of a `File` or `Blob`, at most one past [`MAX_UPLOAD_BYTES`] of them read, and counted when they are in hand: the
/// size the page gives for the file is not looked at, so a file that says it is small and is not is seen to be large.
pub async fn read_bounded(file: &JsValue) -> Result<Vec<u8>, Refusal> {
    let promise = read_file(file, MAX_UPLOAD_BYTES as f64).map_err(|_| Refusal::Unreadable)?;
    let buffer = JsFuture::from(promise)
        .await
        .map_err(|_| Refusal::Unreadable)?;
    let bytes = Uint8Array::new(&buffer);
    check_read(bytes.length() as usize)?;
    Ok(bytes.to_vec())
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

/// Whether the page has a clipboard at all: `navigator.clipboard` is undefined outside a secure context (plain http on an address that
/// is not loopback). Looked at in Rust, so that "there is none" is told apart from a write the browser threw on, with no glue line.
fn clipboard_present() -> bool {
    let get = |from: &JsValue, key: &str| js_sys::Reflect::get(from, &JsValue::from_str(key)).ok();
    get(&js_sys::global(), "navigator")
        .and_then(|navigator| get(&navigator, "clipboard"))
        .is_some_and(|clipboard| !clipboard.is_undefined() && !clipboard.is_null())
}

/// Writes with `navigator.clipboard`: the promise it returns settles with the browser's answer (a refusal rejects it). A page with no
/// clipboard is [`IoError::Unavailable`], before any call is made.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebClipboard;

impl Clipboard for WebClipboard {
    type Done = Promise;
    fn copy_text(&self, text: &str) -> Result<Promise, IoError> {
        if !clipboard_present() {
            return Err(IoError::Unavailable);
        }
        copy_text(text).map_err(|_| IoError::Browser)
    }
    fn copy_png(&self, png: &[u8]) -> Result<Promise, IoError> {
        if !clipboard_present() {
            return Err(IoError::Unavailable);
        }
        copy_image(png, "image/png").map_err(|_| IoError::Browser)
    }
}

/// Opens a [`Link`] in another tab with `noopener` and `noreferrer`.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebOpener;

impl Opener for WebOpener {
    fn open(&self, link: &Link) -> Result<(), IoError> {
        open_tab(link.as_str()).map_err(|_| IoError::Browser)
    }
}

/// Open `url` in another tab if it passes the rule of an address. This takes text of the run, so it is the second look and not the
/// permission: `io_open` of `meldframe-web-rune` calls it for a link the app layer's link rule (`meldframe-app`, `link_rule`) let
/// through and found to be of another origin, and nothing else does.
pub fn open_checked(url: &str) -> Result<(), IoError> {
    check_url(url).map_err(IoError::LinkRefused)?;
    open_tab(url).map_err(|_| IoError::Browser)
}
