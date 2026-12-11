//! The seams: what a shell asks of the browser, and the adapters that answer "not here".

use crate::link::Link;
use crate::name::{NameRefused, download_name, media_type};
use meldframe_text::LinkRefused;

/// Why an I/O call did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IoError {
    /// There is no such thing here (the null adapters, a browser without a clipboard).
    Unavailable,
    /// The name or the type was refused before anything was made.
    Refused(NameRefused),
    /// The URL is not a link that may be opened ([`meldframe_text::check_url`]).
    LinkRefused(LinkRefused),
    /// The browser said no (a permission, no focus, no person's input behind the call).
    Browser,
}

/// The checks a save goes through before any adapter is asked: the name and the type. The one place they are made.
pub fn save_check<'a>(name: &'a str, mime: &'a str) -> Result<(&'a str, &'a str), IoError> {
    let name = download_name(name).map_err(IoError::Refused)?;
    let mime = media_type(mime).map_err(IoError::Refused)?;
    Ok((name, mime))
}

/// Save bytes as a file the person keeps.
pub trait Download {
    fn save(&self, name: &str, mime: &str, bytes: &[u8]) -> Result<(), IoError>;
}

/// Put text or a PNG on the clipboard. `Done` is what the adapter hands back for the outcome that comes later (the browser's
/// promise); the call itself is made at once, in the call of the person's input that asked for it.
pub trait Clipboard {
    type Done;
    fn copy_text(&self, text: &str) -> Result<Self::Done, IoError>;
    fn copy_png(&self, png: &[u8]) -> Result<Self::Done, IoError>;
}

/// Open an external link in another tab, with no way back to this page (`noopener`) and no word of where the person came from
/// (`noreferrer`). Only a [`Link`] is taken, and a [`Link`] is made from a constant of the program.
pub trait Opener {
    fn open(&self, link: &Link) -> Result<(), IoError>;
}

/// The opener that opens nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullOpener;

impl Opener for NullOpener {
    fn open(&self, _: &Link) -> Result<(), IoError> {
        Err(IoError::Unavailable)
    }
}

/// The download that saves nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullDownload;

impl Download for NullDownload {
    fn save(&self, name: &str, mime: &str, _: &[u8]) -> Result<(), IoError> {
        save_check(name, mime)?;
        Err(IoError::Unavailable)
    }
}

/// The clipboard that holds nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullClipboard;

impl Clipboard for NullClipboard {
    type Done = ();
    fn copy_text(&self, _: &str) -> Result<(), IoError> {
        Err(IoError::Unavailable)
    }
    fn copy_png(&self, _: &[u8]) -> Result<(), IoError> {
        Err(IoError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_null_adapters_say_there_is_nothing() {
        assert_eq!(
            NullDownload.save("a.png", "image/png", b"x"),
            Err(IoError::Unavailable)
        );
        assert_eq!(NullClipboard.copy_text("x"), Err(IoError::Unavailable));
        assert_eq!(NullClipboard.copy_png(b"x"), Err(IoError::Unavailable));
        let link = Link::from_constant("https://docs.example.org/").expect("a link");
        assert_eq!(NullOpener.open(&link), Err(IoError::Unavailable));
    }

    #[test]
    fn a_save_is_checked_before_any_adapter_is_asked() {
        assert_eq!(save_check("a.png", "image/png"), Ok(("a.png", "image/png")));
        assert_eq!(
            save_check("../a.png", "image/png"),
            Err(IoError::Refused(NameRefused::Reserved))
        );
        assert_eq!(
            save_check("a.png", "image/png; x=1"),
            Err(IoError::Refused(NameRefused::BadType))
        );
        // Even the null adapter refuses a bad name first: the same answer on every target.
        assert_eq!(
            NullDownload.save("../a", "image/png", b""),
            Err(IoError::Refused(NameRefused::Reserved))
        );
    }
}
