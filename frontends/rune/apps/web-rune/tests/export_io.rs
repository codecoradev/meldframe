//! What the browser's save and copy adapters decide, against fakes of the browser's calls (native: the calls themselves are `js/io.js`,
//! which `scripts/export-e2e.mjs` runs in Chromium). A download is only started and the dialog is told so, a copy is pending until the
//! page's promise answers and carries the number it was given, a call the browser threw on or a rule refused is a failure in words,
//! and a rejection by the browser is told apart by the name of its error.

use meldframe_browser_io::{
    Clipboard as BrowserClipboard, Download, IoError as BrowserError, NameRefused, save_check,
};
use meldframe_io_core::{Clipboard, Copied, FileSave, IoError, SaveRequest, Saved};
use meldframe_web_rune::export_io::{Clip, Files, of_rejection};
use std::cell::RefCell;
use std::rc::Rc;

/// One file a fake download was handed: name, media type, bytes.
type Saved3 = (String, String, Vec<u8>);

/// A download that keeps what it was asked to save, after the checks every save goes through.
#[derive(Default)]
struct FakeDownload {
    saved: Rc<RefCell<Vec<Saved3>>>,
    throws: bool,
}

impl Download for FakeDownload {
    fn save(&self, name: &str, mime: &str, bytes: &[u8]) -> Result<(), BrowserError> {
        let (name, mime) = save_check(name, mime)?;
        if self.throws {
            return Err(BrowserError::Browser);
        }
        self.saved
            .borrow_mut()
            .push((name.to_owned(), mime.to_owned(), bytes.to_vec()));
        Ok(())
    }
}

/// A clipboard whose `Done` is the text it was given, as the browser's is a promise for that write.
struct FakeClipboard {
    answer: Result<(), BrowserError>,
}

impl BrowserClipboard for FakeClipboard {
    type Done = String;
    fn copy_text(&self, text: &str) -> Result<String, BrowserError> {
        self.answer.clone().map(|()| text.to_owned())
    }
    fn copy_png(&self, _: &[u8]) -> Result<String, BrowserError> {
        Err(BrowserError::Unavailable)
    }
}

fn request(name: &'static str) -> SaveRequest<'static> {
    SaveRequest {
        suggested: name,
        mime: "text/html",
        bytes: b"<!doctype html>",
    }
}

#[test]
fn a_download_that_was_clicked_is_started_and_never_done_or_cancelled() {
    let download = FakeDownload::default();
    let saved = Rc::clone(&download.saved);
    assert_eq!(
        Files(download).save(request("Landing.html")),
        Ok(Saved::Started)
    );
    assert_eq!(
        *saved.borrow(),
        [(
            "Landing.html".to_owned(),
            "text/html".to_owned(),
            b"<!doctype html>".to_vec()
        )]
    );
}

#[test]
fn a_download_the_browser_threw_on_or_a_rule_refused_is_a_failure_with_nothing_saved() {
    let download = FakeDownload {
        throws: true,
        ..Default::default()
    };
    let saved = Rc::clone(&download.saved);
    assert_eq!(
        Files(download).save(request("Landing.html")),
        Err(IoError::Failed)
    );
    // A name that could leave the folder is refused before the browser is asked, and is no different to the person.
    let download = FakeDownload::default();
    let saved_again = Rc::clone(&download.saved);
    assert_eq!(
        Files(download).save(request("../Landing.html")),
        Err(IoError::Failed)
    );
    assert!(saved.borrow().is_empty() && saved_again.borrow().is_empty());
    assert_eq!(
        save_check("../x", "text/html"),
        Err(BrowserError::Refused(NameRefused::Reserved)),
        "the rule that refused it is the browser crate's own"
    );
}

#[test]
fn a_copy_is_made_at_once_and_answers_pending_with_the_number_its_promise_comes_back_with() {
    let later: Rc<RefCell<Vec<(String, u64)>>> = Rc::default();
    let log = Rc::clone(&later);
    let clip = Clip::new(FakeClipboard { answer: Ok(()) }, move |done, ticket| {
        log.borrow_mut().push((done, ticket));
    });
    assert_eq!(clip.copy_text("one"), Ok(Copied::Pending(1)));
    assert_eq!(clip.copy_text("two"), Ok(Copied::Pending(2)));
    assert_eq!(
        *later.borrow(),
        [("one".to_owned(), 1), ("two".to_owned(), 2)],
        "each promise goes back with its own number, handed over in the call of the press"
    );
}

#[test]
fn a_copy_the_browser_could_not_even_start_is_a_failure_and_waits_for_nothing() {
    for (answer, want) in [
        (BrowserError::Unavailable, IoError::Unavailable),
        (BrowserError::Browser, IoError::Failed),
    ] {
        let later: Rc<RefCell<Vec<(String, u64)>>> = Rc::default();
        let log = Rc::clone(&later);
        let clip = Clip::new(
            FakeClipboard {
                answer: Err(answer),
            },
            move |done, ticket| {
                log.borrow_mut().push((done, ticket));
            },
        );
        assert_eq!(clip.copy_text("x"), Err(want));
        assert!(later.borrow().is_empty(), "no answer is coming");
    }
}

#[test]
fn the_browser_refusing_a_write_is_told_apart_by_the_name_of_its_error() {
    assert_eq!(of_rejection(Some("NotAllowedError")), IoError::Refused);
    for other in [Some("TypeError"), Some("DataError"), Some(""), None] {
        assert_eq!(of_rejection(other), IoError::Failed, "{other:?}");
    }
}
