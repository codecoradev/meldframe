//! What the editor says about itself in the Rune front end (E8.3.3): the banners over the canvas (the connection that is not live, a
//! client the server turned away, a canvas that could not start), the toast, the empty state of a file with no frame and the error page.
//! It is the Rune copy of `packages/web-feedback` and draws what `AppState` says (`connection`, `pending`, `client_refusal`) with the
//! nodes of the file, and sends [`Out`]: a request for the host, never an action, because none of the four is a rule of the app layer.
//!
//! The crate holds no state of the product and no rule (U2). The state of the connection, the number of changes that wait and the reason
//! the server turned the client away are the app layer's; the words of a refusal ([`notice_for`]) are copied from the web until E8.6. The
//! view state is [`ToastUi`], which the host holds (the message that is up and when it came; it reads no clock, the time is a payload).
//! The editor root of `meldframe-desktop` mounts [`layer`] over its canvas and [`error_page`] in place of the editor while the file
//! has not loaded (`apps/desktop/src/feedback.rs`).
//!
//! Text from the file, a model or the server was made safe once where it entered the app layer (rule U9: the actor, the node names, the
//! refusal codes and the server's message for a refused client), so nothing here cleans it. The two screens that have no app layer
//! behind them get text straight from the platform or the server (the error page, and the reason a canvas could not start), and
//! [`safe`] makes that safe and cuts it, once, in this crate. Every element that shows such a text breaks it anywhere, so a long word
//! with no space stays inside its card.
//!
//! Gaps in the app layer, named and not coded here, for the app layer to close:
//! - it has no accessor for "the file has loaded", so [`empty::shown`] takes the connection leaving `Connecting` as the sign (the web
//!   copy draws only after its document loaded), and none for "the file holds no frame" ([`empty::has_frames`] is the web copy's own
//!   predicate, drawn from `App::nodes()`);
//! - no action for the Retry and Reload buttons that carries its own clock or load (the host answers [`Out::Retry`] with
//!   `Action::Reconnect` and [`Out::Reload`] with a load of the file);
//! - no word for a refusal of an op that has no entry in the table: the code is said, as the web copy does. That includes the refusals
//!   of an export (`out_of_sync`, `not_exportable`, `too_large`, `render_failed`), which read "The change was not made" and are not a
//!   change; the Export section should say its own;
//! - `Event::OpsDropped` (the app layer gave up on ops it could not send) has no word here; a later slice gives it a toast;
//! - `stale_client` says "Reload it", which is the web's word; a native host needs "Restart it".
//!
//! Where it differs from the web copy: `window` or `app` where the web says page or tab, no hint about a WASM bridge, and a banner for
//! a refused client (`client_kind_refused`, `client_too_old`), which the web copy does not have. The empty state is drawn once the
//! connection has left `Connecting` and its button is on only while the connection is live ([`empty::can_add`]); the web copy draws it
//! whatever the connection and turns the button off only when halted. The error page's title is focusable and not a Tab stop
//! (the web copy's `tabindex=-1`), and a host that wants the focus there when the page shows asks `Tx::focus` for [`ERROR_TITLE_KEY`]
//! (Rune's `autofocus` is for modals), as the desktop shell does.
//!
//! Two more differences, both on purpose. An op that the server refused and whose retries ran out is said ([`notice_for`] on
//! `Event::OpRejected` with `retryable` set; the web copy drops the edit with no word). Four sentences of the web copy hold a word that
//! `GLOSSARY.md` avoids ("version", "token", "build", "screen"), and the glossary scan of this crate fails on them, so they read
//! "its current state", "credential", "app" and "make one".

mod banner;
mod banner_view;
pub mod empty;
mod failure;
mod failure_view;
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
pub use failure::{ERROR_TITLE_KEY, ErrorPage, Failure, FailureKind, page_for};
pub use layer::{Props, banner_stack, empty_state, error_page, layer, toast_region};
#[doc(hidden)]
pub use notice::codes;
pub use notice::{image_problem, notice_for, notice_from_events};
pub use out::{Out, Send};
pub use toast::{Toast, ToastUi};
