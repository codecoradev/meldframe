//! What a paste or a drop does in the field, and what the cap is (E8.3.8): text goes into the draft and nothing else does; no
//! paste sends an action before the commit. The caps are the file's (a node's text is at most 20,000 characters, `meldframe-core (check)`):
//! what happens to a longer text, which the file refuses and which keeps the edit open, is in `refused.rs`.

mod common;

use common::*;
use meldframe_app::{Action, TextEditOp};
use meldframe_ui_rune::bound::Theme;
use rune::{ClipboardContent, ClipboardImage, Key};
use std::path::PathBuf;

fn open() -> Rt {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    rt
}

fn commit_text(a: &Action) -> Option<(&str, &str)> {
    match a {
        Action::TextEdit {
            op: TextEditOp::Commit { id, text },
        } => Some((id, text)),
        _ => None,
    }
}

/// A PNG of one pixel as far as the clipboard checks it (the header and a size); the bytes are never decoded here.
fn png() -> ClipboardImage {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend([0, 0, 0, 13]);
    bytes.extend(b"IHDR");
    bytes.extend([0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
    bytes.extend([0, 0, 0, 0]);
    ClipboardImage::from_png(bytes).expect("a PNG header the clipboard takes")
}

#[test]
fn pasted_text_goes_into_the_draft_and_sends_nothing() {
    let mut rt = open();
    rt.paste("Pasted".to_string());
    settle(&mut rt);
    assert_eq!(rt.state.ui.text(), "Pasted", "the selection is replaced");
    assert!(rt.state.sent.is_empty());
    assert!(rt.state.ops.is_empty());
    assert_eq!(rt.state.node_text("t1"), "Hello");
}

#[test]
fn a_paste_of_files_or_of_an_image_alone_inserts_nothing_and_sends_nothing() {
    let mut rt = open();
    rt.paste_content(ClipboardContent::new("").with_files([PathBuf::from("/tmp/a.png")]));
    settle(&mut rt);
    assert_eq!(rt.state.ui.text(), "Hello", "a path is not inserted");
    rt.paste_content(ClipboardContent::new("").with_image(png()));
    settle(&mut rt);
    assert_eq!(rt.state.ui.text(), "Hello", "an image is not inserted");
    assert!(rt.state.sent.is_empty());
    assert!(rt.state.ops.is_empty());
    assert!(
        rt.state.app.state().text_edit.is_some(),
        "the edit is still open"
    );
}

#[test]
fn a_paste_with_text_beside_files_inserts_the_text_and_not_the_paths() {
    let mut rt = open();
    rt.paste_content(ClipboardContent::new("Both").with_files([PathBuf::from("/tmp/a.png")]));
    settle(&mut rt);
    assert_eq!(rt.state.ui.text(), "Both");
    assert!(rt.state.sent.is_empty());
}

#[test]
fn files_dropped_on_the_field_change_nothing_and_send_nothing() {
    let mut rt = open();
    rt.drop_files(vec![PathBuf::from("/tmp/a.txt")], Some((100.0, 70.0)));
    settle(&mut rt);
    assert_eq!(rt.state.ui.text(), "Hello");
    assert!(rt.state.sent.is_empty());
    assert!(rt.state.ops.is_empty());
}

#[test]
fn a_text_of_the_files_cap_commits_as_one_op() {
    let mut rt = open();
    rt.paste("x".repeat(20_000));
    settle(&mut rt);
    press(&mut rt, Key::Enter, cmd());
    assert_eq!(rt.state.ops.len(), 1);
    assert_eq!(rt.state.node_text("t1").chars().count(), 20_000);
    assert!(rt.state.refused.is_empty());
}

#[test]
fn the_text_of_a_node_is_content_and_reaches_the_file_as_it_was_typed() {
    // A bidirectional override and a zero width space in a pasted text. The text of a node is what the file holds and is drawn as
    // written, so the field does not clean it (rule U9 is for text that comes from outside to be displayed); this pins that.
    let mut rt = open();
    let pasted = "a\u{202e}b\u{200b}c";
    rt.paste(pasted.to_string());
    settle(&mut rt);
    assert_eq!(rt.state.ui.text(), pasted);
    press(&mut rt, Key::Enter, cmd());
    assert_eq!(commit_text(&rt.state.sent[0]).map(|c| c.1), Some(pasted));
    assert_eq!(rt.state.node_text("t1"), pasted);
}
