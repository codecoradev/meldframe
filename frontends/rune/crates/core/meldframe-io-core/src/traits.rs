//! The two traits and their null adapters.

/// Why a request did not go through. The words are the view's: an adapter's own message is never shown (it may hold a path or text it
/// was not given by the app layer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoError {
    /// There is nothing to ask here: the null adapters, a shell with no dialog or clipboard.
    Unavailable,
    /// The platform or the person's settings refused (a clipboard that needs a permission the page does not have).
    Refused,
    /// The platform tried and failed (a disk that is full, a path that cannot be written).
    Failed,
}

/// What to save: the name the dialog suggests, the media type and the bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveRequest<'a> {
    /// The name the dialog opens with, safe to use as it is (a stem the app layer cleaned and an extension). The person may change it.
    pub suggested: &'a str,
    pub mime: &'a str,
    pub bytes: &'a [u8],
}

/// How a request that went through ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// The file was written.
    Done,
    /// The person closed the dialog without choosing a place: nothing was written, and that is no failure.
    Cancelled,
}

/// Saves a file through the native file dialog.
pub trait FileSave {
    fn save(&self, request: SaveRequest<'_>) -> Result<Saved, IoError>;
}

/// Puts text on the clipboard.
pub trait Clipboard {
    fn copy_text(&self, text: &str) -> Result<(), IoError>;
}

/// The file dialog that is not there: it saves nothing and says [`IoError::Unavailable`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NullFileSave;

impl FileSave for NullFileSave {
    fn save(&self, _: SaveRequest<'_>) -> Result<Saved, IoError> {
        Err(IoError::Unavailable)
    }
}

/// The clipboard that is not there: it keeps nothing and says [`IoError::Unavailable`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NullClipboard;

impl Clipboard for NullClipboard {
    fn copy_text(&self, _text: &str) -> Result<(), IoError> {
        Err(IoError::Unavailable)
    }
}
