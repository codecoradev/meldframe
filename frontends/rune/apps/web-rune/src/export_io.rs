//! The Export section's file save and clipboard in the browser (E8.3.8, web side): the adapters of `meldframe-browser-io` behind the
//! traits the dialog speaks (`meldframe-io-core`, rule L6).
//!
//! The dialog's traits answer at once and a browser does not, so each adapter says what it knows. A download is a click on a link with
//! `download` that the page never hears back from: [`Files`] answers [`Saved::Started`], and the dialog says the download started and
//! never that the file was saved. The clipboard's write is asynchronous: [`Clip`] makes the call at once, in the call the press came
//! in (a page may write to the clipboard only from a person's input), answers [`Copied::Pending`] with a number, and hands the
//! browser's promise to `later`, which brings the answer back to the shell (`Incoming::Copied`, `meldframe-desktop`) with the same number.
//!
//! The adapters are generic over the browser's calls so that their decisions are tested natively against fakes; the wasm half
//! ([`web`]) plugs `WebDownload` and `WebClipboard` into them. No rule of the editor is here: what is saved or copied is the
//! app layer's file text, whose name was made safe once where it entered the app (U9) and is checked again by `download_name`.

use meldframe_browser_io::{Clipboard as BrowserClipboard, Download, IoError as BrowserError};
use meldframe_io_core::{Clipboard, Copied, FileSave, IoError, SaveRequest, Saved};
use std::cell::Cell;

/// What the dialog says of a call the browser did not make. A name or a type the rules refused is a save that could not be made, like a
/// call the browser threw on: the dialog has no file dialog to blame in a browser, so neither is `Refused`.
fn of_browser(error: &BrowserError) -> IoError {
    match error {
        BrowserError::Unavailable => IoError::Unavailable,
        BrowserError::Refused(_) | BrowserError::LinkRefused(_) | BrowserError::Browser => {
            IoError::Failed
        }
    }
}

/// What the dialog says of a clipboard write that the browser's promise rejected, by the name of the error it rejected with: the page
/// was not allowed (no person's input behind the call, no focus, a permission the person has not given) or it did not work.
pub fn of_rejection(name: Option<&str>) -> IoError {
    match name {
        Some("NotAllowedError") => IoError::Refused,
        _ => IoError::Failed,
    }
}

/// Saves through a [`Download`]: the file goes to the browser, which owns the rest.
#[derive(Debug, Clone, Copy, Default)]
pub struct Files<D>(pub D);

impl<D: Download> FileSave for Files<D> {
    fn save(&self, request: SaveRequest<'_>) -> Result<Saved, IoError> {
        self.0
            .save(request.suggested, request.mime, request.bytes)
            .map_err(|e| of_browser(&e))?;
        Ok(Saved::Started)
    }
}

/// Copies through a browser clipboard and hands what it returns (the promise) to `later` with the number it answered the dialog with.
pub struct Clip<C: BrowserClipboard, L: Fn(C::Done, u64)> {
    clipboard: C,
    later: L,
    last: Cell<u64>,
}

impl<C: BrowserClipboard, L: Fn(C::Done, u64)> std::fmt::Debug for Clip<C, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clip")
            .field("last", &self.last.get())
            .finish_non_exhaustive()
    }
}

impl<C: BrowserClipboard, L: Fn(C::Done, u64)> Clip<C, L> {
    pub fn new(clipboard: C, later: L) -> Self {
        Clip {
            clipboard,
            later,
            last: Cell::new(0),
        }
    }
}

impl<C: BrowserClipboard, L: Fn(C::Done, u64)> Clipboard for Clip<C, L> {
    fn copy_text(&self, text: &str) -> Result<Copied, IoError> {
        let done = self.clipboard.copy_text(text).map_err(|e| of_browser(&e))?;
        let ticket = self.last.get() + 1;
        self.last.set(ticket);
        (self.later)(done, ticket);
        Ok(Copied::Pending(ticket))
    }
}

/// The services of the browser for the Export section: the download, the clipboard, and no PNG (`NO_PNG_IN_BROWSER`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn web() -> meldframe_desktop::ExportIo {
    use export_ui_rune::NO_PNG_IN_BROWSER;
    use js_sys::Promise;
    use meldframe_browser_io::{WebClipboard, WebDownload};
    use meldframe_desktop::{ExportIo, Incoming, post};
    use std::rc::Rc;
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::{JsFuture, spawn_local};

    let clipboard = Clip::new(WebClipboard, |promise: Promise, ticket| {
        spawn_local(async move {
            let result = JsFuture::from(promise)
                .await
                .map(|_| ())
                .map_err(|rejection| of_rejection(name_of(&rejection).as_deref()));
            post(Incoming::Copied { ticket, result });
        });
    });
    fn name_of(error: &JsValue) -> Option<String> {
        js_sys::Reflect::get(error, &JsValue::from_str("name"))
            .ok()
            .and_then(|n| n.as_string())
    }
    ExportIo::new(
        Rc::new(Files(WebDownload)),
        Rc::new(clipboard),
        Some(NO_PNG_IN_BROWSER),
    )
}
