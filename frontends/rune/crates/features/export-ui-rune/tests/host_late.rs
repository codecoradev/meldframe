//! A platform that answers later or not at all, as a browser does: a download that is only started, a copy that is pending until the
//! page's promise settles, and a platform with no PNG. The line says what is known (started, under way) and never "saved" or "copied"
//! before the platform said so; the late answer is for the copy that asked and for nothing that came after.

mod common;

use common::dialogs::*;
use common::live::*;
use common::*;
use export_ui_rune::{NO_PNG_IN_BROWSER, Out, Shown};
use meldframe_io_core::{Copied, IoError, MemoryClipboard, MemorySave, Saved};

fn pending(ticket: u64) -> Adapters {
    Adapters::Memory {
        clipboard: MemoryClipboard::replying(Ok(Copied::Pending(ticket))),
        files: MemorySave::answering(Ok(Saved::Started)),
    }
}

fn said(rt: &LiveRt) -> Option<(bool, String)> {
    let frame = rt
        .state
        .app
        .state()
        .export
        .dialog
        .clone()
        .expect("a dialog")
        .frame;
    rt.state.ui.view_for(&frame).said.map(|s| (s.ok, s.text))
}

/// The page's promise settled: the host hands the answer to the view.
fn settle_copy(rt: &mut LiveRt, ticket: u64, result: Result<(), IoError>) -> bool {
    let mut changed = false;
    rt.update(|s, _| changed = s.ui.settle_copy(ticket, result));
    settle(rt);
    changed
}

#[test]
fn a_download_that_was_started_says_started_and_never_saved() {
    let mut rt = opened_with(pending(1));
    send(&mut rt, Out::Save);
    assert_eq!(
        said(&rt),
        Some((true, "Download of Landing.html started.".to_owned()))
    );
    let line = under(&rt, "export-said").expect("the line is on the page");
    assert!(!line.contains("saved"), "{line}");
    assert_eq!(saved(&rt).len(), 1, "the file went to the adapter once");
}

#[test]
fn a_pending_copy_says_it_is_under_way_until_the_page_answers_and_then_says_how_it_ended() {
    let mut rt = opened_with(pending(4));
    send(&mut rt, Out::Copy);
    assert_eq!(said(&rt), Some((true, "Copying Landing.html…".to_owned())));
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("Copying Landing.html…")
    );
    assert!(settle_copy(&mut rt, 4, Ok(())));
    assert_eq!(said(&rt), Some((true, "Landing.html copied.".to_owned())));
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("Landing.html copied.")
    );
    // An answer that comes twice changes nothing the second time.
    assert!(!settle_copy(&mut rt, 4, Err(IoError::Refused)));
    assert_eq!(said(&rt), Some((true, "Landing.html copied.".to_owned())));
}

#[test]
fn a_pending_copy_the_browser_refused_says_so_in_words_and_as_a_failure() {
    for (error, words) in [
        (IoError::Refused, "The clipboard did not allow copying."),
        (IoError::Failed, "Copying did not work."),
    ] {
        let mut rt = opened_with(pending(9));
        send(&mut rt, Out::Copy);
        assert!(settle_copy(&mut rt, 9, Err(error)));
        assert_eq!(said(&rt), Some((false, words.to_owned())));
    }
}

#[test]
fn an_answer_for_a_copy_that_is_gone_changes_nothing() {
    // Another number: not this copy.
    let mut rt = opened_with(pending(2));
    send(&mut rt, Out::Copy);
    assert!(!settle_copy(&mut rt, 3, Ok(())));
    assert_eq!(said(&rt), Some((true, "Copying Landing.html…".to_owned())));
    // The person showed the other file, so the line is gone and the answer is for a line that is not there.
    send(&mut rt, Out::Shown(Shown::Css));
    assert!(!settle_copy(&mut rt, 2, Ok(())));
    assert_eq!(said(&rt), None);
    // A save said something else since.
    send(&mut rt, Out::Copy);
    send(&mut rt, Out::Save);
    assert!(!settle_copy(&mut rt, 2, Ok(())));
    assert_eq!(
        said(&rt),
        Some((true, "Download of meldframe.css started.".to_owned()))
    );
    // The dialog closed and opened again: a new dialog, nothing under way.
    send(&mut rt, Out::Copy);
    tell(&mut rt, meldframe_app::Action::CloseExport {});
    tell(&mut rt, meldframe_app::Action::OpenExport {});
    assert!(!settle_copy(&mut rt, 2, Ok(())));
    assert_eq!(said(&rt), None);
}

#[test]
fn a_platform_with_no_png_turns_the_buttons_off_and_says_why_in_fixed_words() {
    let mut rt = opened();
    let before = under(&rt, "export-plan").unwrap_or_default();
    assert!(before.contains("Landing"), "{before}");
    rt.update(|s, _| s.png_unavailable = Some(NO_PNG_IN_BROWSER));
    settle(&mut rt);
    let section = under(&rt, "export-plan").expect("the plan line");
    assert_eq!(section, NO_PNG_IN_BROWSER);
    assert!(!element(&rt, "export-png").expect("the button").focusable);
    // The HTML is still there to take: the dialog's file buttons work.
    assert!(element(&rt, "export-copy").expect("copy").focusable);
    send(&mut rt, Out::Tab(export_ui_rune::Tab::Png));
    assert_eq!(
        under(&rt, "export-dialog-plan").as_deref(),
        Some(NO_PNG_IN_BROWSER)
    );
    assert!(
        !element(&rt, "export-dialog-png")
            .expect("the dialog's button")
            .focusable
    );
}
