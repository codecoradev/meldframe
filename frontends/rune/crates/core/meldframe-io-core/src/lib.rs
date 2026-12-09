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

//!
//! # The shape is synchronous, on purpose and for now
//!
//! `save` and `copy_text` return when the platform has answered. That suits a native shell, whose file dialog and clipboard can be
//! asked on the spot, and it keeps the view's word for the answer in one place, but it is not honest for every platform, and E8.3.8
//! (the os adapters) may change the shape: a browser adapter cannot implement `copy_text` as it stands (the clipboard of a page is
//! asynchronous, as the web copy's `copyText` is), cannot report [`Saved::Cancelled`] (a download is a request the page never
//! hears back from), and a native dialog that blocks stalls the frame loop while it is open. The traits carry no `Send` or `Sync`
//! bound, and the memory adapters keep what they were given in a `RefCell`, because a window's view runs on one thread.
//!
//! The alternative that was weighed is the one the PNG already takes: an app-layer `Effect` for the shell to carry out, and an
//! `Action` that brings its answer back (`Effect::Raster` with a sink, as the section's Export as PNG works). It would make both
//! platforms honest and keep the view free of the platform, at the price of the answer (the line "copied" or "saved") being a state of
//! the app layer and no longer a return value. It was not chosen for this slice because the epic's box asks literally for an `os`
//! trait with a null adapter, and an `os` crate can implement only a trait that lives in a `core` crate (as `meldframe-net-core` does
//! for the network); a new `core` crate with two small traits was the smallest thing that meets it.
//!
//! So "save" has two seams today: the PNG goes through an `Effect` and its sink, the HTML and the stylesheet through [`FileSave`].
//! Reconciling them is for E8.3.8, with the real adapters in hand.
//!
//! # What the browser adapter changed (E8.3.8, web side)
//!
//! The shape stays synchronous, and it says what a browser can honestly say. A save may answer [`Saved::Started`] (a download is a
//! click on a link: the page never learns whether the file landed), and a copy may answer [`Copied::Pending`] with a number, the
//! clipboard's promise settling later and coming back to the host with that number. A view words each of them as what it is (started,
//! under way) and never as done, and the late answer is the host's to hand back; the traits carry no callback because a window's view
//! runs on one thread and the host already has a way to be told things (`Incoming` in `meldframe-desktop`).

mod memory;
mod traits;

pub use memory::{MemoryClipboard, MemorySave};
pub use traits::{
    Clipboard, Copied, FileSave, IoError, NullClipboard, NullFileSave, SaveRequest, Saved,
};
