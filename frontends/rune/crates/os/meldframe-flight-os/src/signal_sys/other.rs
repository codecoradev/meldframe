//! No fatal-signal handler on this system: the same entry point, which says so.

use meldframe_flight::{BuildInfo, RunId};

use crate::DirStore;
use crate::signal_types::{SignalError, SignalGuard};

pub(crate) fn install(
    _store: &DirStore,
    _run: &RunId,
    _build: &BuildInfo,
) -> Result<SignalGuard, SignalError> {
    Err(SignalError::Unsupported)
}
