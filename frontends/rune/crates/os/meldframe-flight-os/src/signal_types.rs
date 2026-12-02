//! What the fatal-signal handler and the program share: the name of its report file, the tick, the guard and the errors.

use std::sync::atomic::{AtomicU64, Ordering};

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
