//! The browser's own I/O behind traits with null adapters (E8.4.2, rule L6): [`Download`] saves a file, [`Clipboard`] puts text
//! or a PNG on the clipboard. The rules that decide what may be saved ([`save_check`]) are plain Rust and tested natively; the
//! web adapters (wasm only) call the few lines of `js/io.js`, which a script counts and a test holds under 40.
//!
//! The null adapters do nothing and say so ([`IoError::Unavailable`]), so a shell without a browser (the native window, a
//! test) has the same seam. No editor rule is here: the app layer decides what is saved or copied.

mod name;
mod traits;
#[cfg(target_arch = "wasm32")]
mod web;

pub use name::{NameRefused, download_name, media_type};
pub use traits::{Clipboard, Download, IoError, NullClipboard, NullDownload, save_check};
#[cfg(target_arch = "wasm32")]
pub use web::{WebClipboard, WebDownload};
