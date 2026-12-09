//! The null adapters do nothing and say so, and the memory adapters keep what they were asked: the two things a view's tests lean on.

use meldframe_io_core::{
    Clipboard, Copied, FileSave, IoError, MemoryClipboard, MemorySave, NullClipboard, NullFileSave,
    SaveRequest, Saved,
};

fn request() -> SaveRequest<'static> {
    SaveRequest {
        suggested: "Landing.html",
        mime: "text/html",
        bytes: b"<!doctype html>",
    }
}

#[test]
fn the_null_adapters_save_and_copy_nothing_and_say_unavailable() {
    assert_eq!(NullFileSave.save(request()), Err(IoError::Unavailable));
    assert_eq!(NullClipboard.copy_text("x"), Err(IoError::Unavailable));
}

#[test]
fn a_memory_dialog_keeps_each_request_whatever_it_answers_and_answers_as_told() {
    for answer in [
        Ok(Saved::Done),
        Ok(Saved::Cancelled),
        Ok(Saved::Started),
        Err(IoError::Refused),
        Err(IoError::Failed),
    ] {
        let dialog = MemorySave::answering(answer);
        assert_eq!(dialog.save(request()), answer);
        assert_eq!(
            dialog.files(),
            [(
                "Landing.html".to_owned(),
                "text/html".to_owned(),
                b"<!doctype html>".to_vec()
            )],
            "{answer:?}: the request is kept"
        );
    }
}

#[test]
fn a_memory_clipboard_keeps_each_text_in_order_and_answers_as_told() {
    let ok = MemoryClipboard::answering(Ok(()));
    assert_eq!(ok.copy_text("one"), Ok(Copied::Done));
    assert_eq!(ok.copy_text("two"), Ok(Copied::Done));
    assert_eq!(ok.texts(), ["one", "two"]);
    let refused = MemoryClipboard::answering(Err(IoError::Refused));
    assert_eq!(refused.copy_text("x"), Err(IoError::Refused));
    assert_eq!(refused.texts(), ["x"], "a refused text was still asked for");
}

#[test]
fn a_memory_clipboard_can_answer_that_the_copy_is_pending() {
    let later = MemoryClipboard::replying(Ok(Copied::Pending(7)));
    assert_eq!(later.copy_text("x"), Ok(Copied::Pending(7)));
    assert_eq!(later.texts(), ["x"]);
}
