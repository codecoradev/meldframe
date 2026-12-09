//! The Export dialog on a platform whose save and copy are not answered on the spot, as a browser's are (E8.3.8, web side), through
//! Rune's headless runtime and the real app layer: a save says the download started and never that the file was saved, a copy says it
//! is under way until the page's promise answers (`Incoming::Copied`) and then says how it ended, an answer for a copy that is no
//! longer the line's changes nothing, and a platform that has no PNG turns the PNG buttons off and says why, with no request made.
//! The adapters here are the memory ones of `meldframe-io-core`; the browser's own are `apps/web-rune` and its Chromium script.

use export_ui_rune::NO_PNG_IN_BROWSER;
use meldframe_app::Action;
use meldframe_desktop::editor::Root;
use meldframe_desktop::{ExportIo, Incoming, headless};
use meldframe_io_core::{Copied, IoError, MemoryClipboard, MemorySave, Saved};
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::design::*;

/// A window on the editor root whose Export section has a browser's kind of services: a download that is only started, a copy that is
/// pending and a PNG that cannot be drawn. The memory adapters are kept to read what they were asked.
fn browser_window() -> (Rt, Rc<MemorySave>, Rc<MemoryClipboard>) {
    let files = Rc::new(MemorySave::answering(Ok(Saved::Started)));
    let clipboard = Rc::new(MemoryClipboard::replying(Ok(Copied::Pending(1))));
    let (f, c) = (Rc::clone(&files), Rc::clone(&clipboard));
    let mut rt = headless::runtime_of(Root::Editor, TALL, move || {
        let mut s = state(vec!["root".into()]);
        s.set_export_io(ExportIo::new(
            Rc::clone(&f) as _,
            Rc::clone(&c) as _,
            Some(NO_PNG_IN_BROWSER),
        ));
        s
    });
    settle(&mut rt);
    click(&mut rt, "export-html");
    (rt, files, clipboard)
}

fn said(rt: &Rt) -> Option<String> {
    text_under(rt, "export-said")
}

fn copy_answered(rt: &mut Rt, ticket: u64, result: Result<(), IoError>) {
    rt.update(|s, _| {
        s.receive(Incoming::Copied { ticket, result });
    });
    settle(rt);
}

#[test]
fn save_hands_the_file_to_the_browser_and_says_the_download_started() {
    let (mut rt, files, _) = browser_window();
    let html = rt
        .state
        .app()
        .state()
        .export
        .dialog
        .clone()
        .expect("a dialog")
        .html;
    click(&mut rt, "export-save");
    assert_eq!(
        said(&rt).as_deref(),
        Some("Download of Page.html started."),
        "the word is started: the page cannot know the file landed"
    );
    let saved = files.files();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].0, "Page.html");
    assert_eq!(saved[0].1, "text/html");
    assert_eq!(saved[0].2, html.into_bytes());
}

#[test]
fn copy_says_it_is_under_way_until_the_answer_comes_back_and_then_how_it_ended() {
    let (mut rt, _, clipboard) = browser_window();
    click(&mut rt, "export-copy");
    assert_eq!(said(&rt).as_deref(), Some("Copying Page.html…"));
    assert_eq!(clipboard.texts().len(), 1, "asked once, in the press");
    copy_answered(&mut rt, 1, Ok(()));
    assert_eq!(said(&rt).as_deref(), Some("Page.html copied."));
    // A copy the browser refused is said as a failure, in the view's words.
    click(&mut rt, "export-copy");
    assert_eq!(said(&rt).as_deref(), Some("Copying Page.html…"));
    copy_answered(&mut rt, 1, Err(IoError::Refused));
    assert_eq!(
        said(&rt).as_deref(),
        Some("The clipboard did not allow copying.")
    );
}

#[test]
fn an_answer_for_a_copy_that_is_gone_is_not_shown() {
    let (mut rt, _, _) = browser_window();
    click(&mut rt, "export-copy");
    // Another number: not the copy the line is about.
    copy_answered(&mut rt, 2, Ok(()));
    assert_eq!(said(&rt).as_deref(), Some("Copying Page.html…"));
    // The dialog closed and opened again: the answer of the first one finds a new dialog.
    click(&mut rt, "export-close");
    click(&mut rt, "export-html");
    copy_answered(&mut rt, 1, Ok(()));
    assert_eq!(said(&rt), None);
}

#[test]
fn a_platform_with_no_png_says_so_in_the_section_and_the_dialog_and_makes_no_request() {
    let (mut rt, _, _) = browser_window();
    let before = rt.state.outbox().len();
    assert_eq!(
        text_under(&rt, "export-plan").as_deref(),
        Some(NO_PNG_IN_BROWSER)
    );
    assert!(!must(&rt, "export-png").focusable);
    click(&mut rt, "tab-png");
    assert_eq!(
        text_under(&rt, "export-dialog-plan").as_deref(),
        Some(NO_PNG_IN_BROWSER)
    );
    assert!(!must(&rt, "export-dialog-png").focusable);
    click(&mut rt, "export-dialog-png");
    assert_eq!(rt.state.outbox().len(), before, "nothing asked of anyone");
    // The HTML is still there to take, and the section's button, once the dialog is closed, is as off as it was.
    click(&mut rt, "tab-html");
    assert!(must(&rt, "export-copy").focusable && must(&rt, "export-save").focusable);
    act(&mut rt, vec![Action::CloseExport {}]);
    click(&mut rt, "export-png");
    assert_eq!(rt.state.outbox().len(), before, "the section asked nothing");
}

#[test]
fn the_default_services_are_the_null_ones_and_a_png_is_still_asked_for() {
    let mut rt = window_tall(&["root"]);
    click(&mut rt, "export-png");
    assert!(
        rt.state.outbox().iter().any(|e| is_effect(e, "Raster")),
        "the desktop's state of things is unchanged"
    );
}
