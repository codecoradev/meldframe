//! The answers of the server and the frames of the live socket, checked in the app layer (audit finding T6, issue 323).
//!
//! The shell hands over the status and the text it received (`meldframe_app_model::Wire`); this reads the text with the serde
//! types of the app layer and holds each field to the bound the server itself keeps: the constants of the crate that owns
//! the rule (`meldframe-activity`, `meldframe_activity::checkpoints`, `meldframe-text`), never a copy of them here.
//!
//! "Everything here comes from the network and is trusted for nothing": a body that is not the server's (a proxy's page, a
//! field missing, mistyped or out of bound) is the failure of its request with the code `unavailable`, and the state does
//! not change. A field that no one here knows is ignored, as the server may add one: the answers are tolerant of what they
//! do not read and strict about what they do (the rule is written once, in `docs/architecture.md` section 3d). A frame that
//! does not pass is ignored: it is a hint over the log, and a fetch heals the gap. The checks that follow
//! (`RawHeader::check`, `AssetPage::is_valid`, the label rule of a row) are the app's second line and stay where they are.

mod assets;
mod batches;
mod checkpoints;
mod ops;
mod raster;
mod refusal;
mod subscribe;
mod wire;

pub use raster::ask_is_safe;
pub use wire::action_of;
pub(crate) use wire::{error_code, is_code};
