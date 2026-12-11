//! The browser's own I/O behind traits with null adapters (E8.4.2, rule L6): [`Download`] saves a file, [`Clipboard`] puts text
//! or a PNG on the clipboard, [`Opener`] opens an external [`Link`] (the rule of its address is `meldframe_text::check_url`, and a link is made from a constant; whether a link may be opened at all is the app layer's, `meldframe_app::link_rule`). The rules that decide what may be saved ([`save_check`]) are plain Rust and tested natively; the
//! web adapters (wasm only) call the few lines of `js/io.js`, which a script counts and a test holds under 40.
//!
//! What a pasted or dropped file must pass before it is read and uploaded, and what the server's answer to the upload is called,
//! is [`intake`]: plain Rust, with the words the person reads.
//!
//! The null adapters do nothing and say so ([`IoError::Unavailable`]), so a shell without a browser (the native window, a
//! test) has the same seam. No editor rule is here: the app layer decides what is saved, copied or opened.

mod intake;
mod link;
mod name;
mod traits;
#[cfg(target_arch = "wasm32")]
mod web;

pub use intake::{MAX_UPLOAD_BYTES, Refusal, check_read, of_answer, plan};
pub use link::Link;
pub use name::{NameRefused, download_name, media_type};
pub use traits::{
    Clipboard, Download, IoError, NullClipboard, NullDownload, NullOpener, Opener, save_check,
};
#[cfg(target_arch = "wasm32")]
pub use web::{WebClipboard, WebDownload, WebOpener, open_checked, read_bounded};
