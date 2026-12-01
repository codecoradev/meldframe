//! The fatal-signal handler: a report written with `open` and `write` only, then the signal as the system would have
//! delivered it.

use meldframe_flight::{BuildInfo, RunId};

use crate::DirStore;
pub use crate::signal_types::{SIGNAL_REPORT, SignalError, SignalGuard};

/// Installs a handler for `SIGSEGV`, `SIGBUS`, `SIGILL`, `SIGFPE` and `SIGABRT` that writes `report-signal.json` in
/// the directory of `run` and then lets the signal act as it would have (the process dies of it, with a core file
/// where the system makes one). The directory must exist: call this after `Flight::start`.
///
/// The handler is async-signal-safe: everything it writes was formatted here, at install, and what it does is
/// `open`, one `write`, `close` and `raise`, with no allocation and no lock (not the recorder's: `Flight::report` is
/// not safe in a handler). The report has the shape of a signal report of the recorder, with the signal's name, the
/// tick last noted and no recent entries: those live in the ring behind a lock, and the log on disk has them.
///
/// It runs on an alternate stack, so that it also runs for a stack overflow: the thread that installs it gets one if it
/// has none, and the threads that the standard library starts have one of their own. A thread made some other way
/// (by a driver) has none, and an overflow there ends the process without a report. The handler replaces the one the
/// runtime installs for a stack overflow, so the runtime's message about it is not printed. Where the system has no
/// handler this returns [`SignalError::Unsupported`]; a Windows handler is not written yet, and neither is
/// macOS's behaviour proven (the code is the same Unix code).
pub fn install_signal_handler(
    store: &DirStore,
    run: &RunId,
    build: &BuildInfo,
) -> Result<SignalGuard, SignalError> {
    crate::signal_sys::install(store, run, build)
}
