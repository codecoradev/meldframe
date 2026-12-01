//! What a shell does for a view outside its window, behind traits (rule L6): [`FileSave`] saves a file through the native file dialog
//! and [`Clipboard`] puts text on the clipboard. A view sends its request through the trait and says in words what came back; it
//! never reaches for the platform, so a test, a build with no dialog and a shell that has none (a headless run) hand it
//! [`NullFileSave`] and [`NullClipboard`], which do nothing and say so ([`IoError::Unavailable`]), and the view's words for that
//! are held by its own tests.
//!
//! This crate holds no platform code and no rule: the adapters of a platform (the native dialog of a desktop, the browser's
//! download and clipboard) are `os` crates that implement the traits, and the text a request carries is safe to use as it is because
//! the app layer made it so (rule U9: a file name is `meldframe-app`'s `file_stem` with an extension). [`MemorySave`] and
//! [`MemoryClipboard`] keep what they are given, for the tests of a view that has to say what it sent.

mod memory;
mod traits;

pub use memory::{MemoryClipboard, MemorySave};
pub use traits::{Clipboard, FileSave, IoError, NullClipboard, NullFileSave, SaveRequest, Saved};
