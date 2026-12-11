//! The glue the tool modules of the HTTP adapter share, written once: the server clock, the failed call of a route and the answer of a tool.

mod answer;
#[cfg(any(feature = "activity", feature = "checkpoints"))]
mod clock;
mod listing;

#[cfg(any(feature = "activity", feature = "checkpoints", feature = "files"))]
mod route;

#[cfg(any(feature = "assets", feature = "export", feature = "variables-import"))]
pub(crate) use answer::failure;
pub(crate) use answer::{Body, args, error, failed, invalid};
#[cfg(any(feature = "activity", feature = "checkpoints"))]
pub(crate) use clock::now_ms;
#[cfg(feature = "review")]
pub(crate) use listing::add_tool_listing;
#[cfg(feature = "files")]
pub(crate) use listing::delete_tool_listing;
pub(crate) use listing::{change_tool_listing, read_tool_listing};
#[cfg(any(feature = "activity", feature = "checkpoints", feature = "files"))]
pub(crate) use route::Fail;
