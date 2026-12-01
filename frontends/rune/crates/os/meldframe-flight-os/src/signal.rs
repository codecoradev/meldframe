//! The fatal-signal handler: a report written with `open` and `write` only, then the signal as the system would have
//! delivered it.

use std::sync::atomic::{AtomicU64, Ordering};

use meldframe_flight::{BuildInfo, RunId};

use crate::DirStore;

/// The name of the report file of a fatal signal in a run's directory. It is not one of the numbered reports of
/// `Flight::report`: the handler cannot take the recorder's lock to learn the next number, so it has a name of its
/// own, and the file name passes `valid_file_name`.
pub const SIGNAL_REPORT: &str = "report-signal.json";

/// The tick the program last told the handler about: the handler cannot call the program's clock.
pub(crate) static TICK: AtomicU64 = AtomicU64::new(0);

/// Why the handler was not installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalError {
    /// A handler is installed already: a process has one, and it is installed once.
    AlreadyInstalled,
    /// This system has no handler (everything but Unix today).
    Unsupported,
    /// The path or the report text did not fit what the handler can hold.
    TooLong,
    /// A system call refused; the text says which.
    Os(&'static str),
}

/// What the installed handler leaves with the program: a way to tell it the tick.
#[derive(Debug)]
pub struct SignalGuard(());

impl SignalGuard {
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn new() -> Self {
        SignalGuard(())
    }

    /// Tells the handler the tick of the program now (the same count the recorder's events carry), so that a report
    /// written in a signal says when. A store of one atomic: cheap enough to call on every frame.
    pub fn note_tick(&self, tick: u64) {
        TICK.store(tick, Ordering::Relaxed);
    }
}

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
