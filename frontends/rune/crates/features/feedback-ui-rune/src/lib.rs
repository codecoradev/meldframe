//! What the editor says about itself in the Rune front end (E8.3.3): the banners over the canvas (the connection that is not live, a
//! client the server turned away, a canvas that could not start) and the toast. It is the Rune copy of both of `packages/web-feedback` and
//! draws what `AppState` says (`connection`, `pending`, `client_refusal`), and sends [`Out`]: a request for the host, never an action,
//! because a retry and a reload are not rules of the app layer. The empty state of a file with no frame and the error page
//! come in the next slice.
//!
//! The crate holds no state of the product and no rule (U2). The state of the connection, the number of changes that wait and the reason
//! the server turned the client away are the app layer's; the words of a refusal ([`notice_for`]) are copied from the web until E8.6.
//! The toast's view state is [`ToastUi`], held by the host: it reads no clock, the time is a payload. Not wired into the editor root of the desktop shell: a later slice mounts
//! [`layer`] over the canvas.
//!
//! Text from the file, a model or the server was made safe once where it entered the app layer (rule U9: the refusal codes, the server's message for a
//! refused client), so nothing here cleans it. The reason a canvas could not start comes straight from the platform, and [`safe`] makes
//! it safe and cuts it, once, in this crate.
//!
//! Gaps in the app layer, named and not coded here: no action for the Retry and Reload buttons that carries its own clock or load (the
//! host answers [`Out::Retry`] with `Action::Reconnect` and [`Out::Reload`] with a load of the file), and no word for a refusal of an op
//! that has no entry in the table (the code is said, as the web copy does).
//!
//! Where it differs from the web copy: `window` or `app` where the web says page or tab, no hint about a WASM bridge, a banner for a
//! refused client (`client_kind_refused`, `client_too_old`), which the web copy does not have, and "This app is older than the server
//! accepts" and "its current state" where the web copy's words are avoided by `GLOSSARY.md`. An op that the server refused and whose retries
//! ran out is said ([`notice_for`], `Event::OpRejected` with `retryable` set); the web copy drops the edit with no word.

mod banner;
mod banner_view;
/// Test support: the keys of the parts, which the tests ask the tree for. Not an interface for a host.
#[doc(hidden)]
pub mod keys;
mod layer;
mod look;
mod notice;
mod out;
mod safe;
mod toast;
mod toast_view;

pub use banner::{Banner, BannerAction, Tone, banners, canvas_banner, connection_banner};
pub use layer::{Props, banner_stack, layer, toast_region};
#[doc(hidden)]
pub use notice::codes;
pub use notice::{image_problem, notice_for, notice_from_events};
pub use out::{Out, Send};
pub use toast::{Toast, ToastUi};
