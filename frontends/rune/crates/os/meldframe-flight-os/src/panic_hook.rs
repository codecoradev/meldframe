//! The panic hook: a report of every panic of the process, written through the flight recorder, that never waits.

use std::panic::{self, PanicHookInfo};
use std::sync::{Arc, Mutex, TryLockError};

use meldframe_flight::report::{Payload, PayloadClass};
use meldframe_flight::{Flight, Location, ReportKind, Store};

/// The recorder as the hook and the program share it. The program locks it to log an event; the hook only ever tries.
pub type SharedFlight<S> = Arc<Mutex<Flight<S>>>;

/// The tick of the next entry, supplied by the program: nothing in the recorder reads a clock.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// What the hook may be asked to do differently.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PanicOptions {
    /// Keep the scrubbed first line of the message, the name of the thread and the free text of the newest entries
    /// (`Payload::with_first_line`). For a build for developers only: a message can hold the content of a file. Off
    /// by default.
    pub first_line: bool,
}

/// What became of the report of one panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The report is on disk.
    Written,
    /// The lock was held, by this thread (the panic began inside a call on the flight) or by another one, so there is
    /// no report: waiting for it could hang the process in the hook, which is worse than a missing report.
    Busy,
    /// The run had written its 8 reports already.
    Capped,
    /// The store could not write the report.
    Failed,
}

/// Writes the report of one panic through `flight`, without ever waiting for its lock. A lock that an earlier panic
/// poisoned is used all the same: the recorder keeps no state that a half-done call would make unsafe to read, and a
/// report is worth more than the doubt.
pub fn report_panic<S: Store>(flight: &Mutex<Flight<S>>, tick: u64, kind: &ReportKind) -> Outcome {
    let mut guard = match flight.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        Err(TryLockError::WouldBlock) => return Outcome::Busy,
    };
    // A panic that comes after the eight reports takes the last slot: caught panics may have used the others, and the one
    // that ends the program must not be the one without a report.
    let written = match kind {
        ReportKind::Panic { .. } => guard.report_latest(tick, kind),
        _ => guard.report(tick, kind),
    };
    match written {
        Ok(Some(_)) => Outcome::Written,
        Ok(None) => Outcome::Capped,
        Err(_) => Outcome::Failed,
    }
}

/// Installs a panic hook that writes a report through `flight`, then calls the hook that was installed before it (the
/// standard one prints the message to the error stream, which is the person's terminal and not a report).
///
/// The hook runs on the thread that panicked, with whatever locks that thread holds, so it takes the flight lock with
/// `try_lock` and gives up when it is not free ([`Outcome::Busy`]). It makes no promise of being free of panics itself
/// beyond using none of the operations that panic (no indexing, no `unwrap`): a panic inside a hook makes the runtime
/// abort. A double panic (a destructor that panics while another panic unwinds) calls the hook for each of the two,
/// and for the "panic in a destructor during cleanup" that the runtime itself raises on some versions, and then the
/// runtime aborts, as it always does. Only the first line of the message can be kept, and only with
/// [`PanicOptions::first_line`].
///
/// The hook is process-wide and replaces the one before it for good; call this once, at start.
pub fn install_panic_hook<S: Store + Send + 'static>(
    flight: SharedFlight<S>,
    clock: Clock,
    options: PanicOptions,
) {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let kind = panic_kind(info, options);
        let _ = report_panic(&flight, clock(), &kind);
        previous(info);
    }));
}

/// The report record of one panic: the class and length of the message (and its first line when asked), where it
/// happened and the thread.
fn panic_kind(info: &PanicHookInfo<'_>, options: PanicOptions) -> ReportKind {
    let payload = info.payload();
    let (class, text) = if let Some(s) = payload.downcast_ref::<&'static str>() {
        (PayloadClass::Str, *s)
    } else if let Some(s) = payload.downcast_ref::<String>() {
        (PayloadClass::String, s.as_str())
    } else {
        (PayloadClass::Other, "")
    };
    let payload = if options.first_line {
        Payload::with_first_line(class, text)
    } else {
        Payload::hidden(class, text)
    };
    ReportKind::Panic {
        payload,
        location: info.location().map(|l| Location {
            file: l.file().to_owned(),
            line: l.line(),
            column: l.column(),
        }),
        thread: std::thread::current().name().map(str::to_owned),
    }
}
