//! The glue the tool modules of the HTTP adapter share, written once: the server clock, the failed call of a route and the answer of a tool.

mod answer;
#[cfg(any(feature = "activity", feature = "checkpoints"))]
mod clock;

#[cfg(any(feature = "activity", feature = "checkpoints"))]
mod route;

#[cfg(any(feature = "assets", feature = "export", feature = "variables-import"))]
pub(crate) use answer::failure;
pub(crate) use answer::{Body, args, error, failed, invalid};
#[cfg(any(feature = "activity", feature = "checkpoints"))]
pub(crate) use clock::now_ms;
#[cfg(any(feature = "activity", feature = "checkpoints"))]
pub(crate) use route::Fail;
