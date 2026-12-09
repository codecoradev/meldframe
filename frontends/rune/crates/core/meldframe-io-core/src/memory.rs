//! Adapters that keep what they are given, for the tests of a view.

use crate::{Clipboard, Copied, FileSave, IoError, SaveRequest, Saved};
use std::cell::RefCell;

/// A file dialog that answers as it was told to and keeps every file it was asked to save as `(name, mime, bytes)`.
#[derive(Debug)]
pub struct MemorySave {
    answer: Result<Saved, IoError>,
    files: RefCell<Vec<(String, String, Vec<u8>)>>,
}

impl MemorySave {
    /// A dialog that answers `answer` to every request.
    pub fn answering(answer: Result<Saved, IoError>) -> MemorySave {
        MemorySave {
            answer,
            files: RefCell::new(Vec::new()),
        }
    }
    /// The requests so far, oldest first, also those that were cancelled or refused.
    pub fn files(&self) -> Vec<(String, String, Vec<u8>)> {
        self.files.borrow().clone()
    }
}

impl FileSave for MemorySave {
    fn save(&self, r: SaveRequest<'_>) -> Result<Saved, IoError> {
        self.files
            .borrow_mut()
            .push((r.suggested.to_owned(), r.mime.to_owned(), r.bytes.to_vec()));
        self.answer
    }
}

/// A clipboard that answers as it was told to and keeps every text it was asked to copy.
#[derive(Debug)]
pub struct MemoryClipboard {
    answer: Result<Copied, IoError>,
    texts: RefCell<Vec<String>>,
}

impl MemoryClipboard {
    /// A clipboard that answers `answer` to every request (`Ok(())` is a copy that is done).
    pub fn answering(answer: Result<(), IoError>) -> MemoryClipboard {
        MemoryClipboard::replying(answer.map(|()| Copied::Done))
    }
    /// A clipboard that answers `answer` to every request, a copy that is pending among the answers it can give.
    pub fn replying(answer: Result<Copied, IoError>) -> MemoryClipboard {
        MemoryClipboard {
            answer,
            texts: RefCell::new(Vec::new()),
        }
    }
    /// The texts so far, oldest first.
    pub fn texts(&self) -> Vec<String> {
        self.texts.borrow().clone()
    }
}

impl Clipboard for MemoryClipboard {
    fn copy_text(&self, text: &str) -> Result<Copied, IoError> {
        self.texts.borrow_mut().push(text.to_owned());
        self.answer
    }
}
