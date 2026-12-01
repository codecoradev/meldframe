//! The operating-system half of the local flight recorder (E8.5.4, rule D5), native only.
//!
//! `meldframe-flight` holds the rules (events, reports, caps, retention) and no I/O; this crate fills its `Store` trait
//! with real directories ([`DirStore`]), installs the panic hook ([`install_panic_hook`]) and the fatal-signal handler
//! ([`install_signal_handler`], Unix), takes the report of a lost GPU ([`GpuLossWatch`]) and builds the support bundle
//! ([`build_bundle`], [`write_bundle`]); [`Recorder`] does all of it for a process. It sits in the Rune workspace
//! beside `meldframe-net`, because the desktop shell is its only user, and it is not portable: `std::fs`, signals and
//! threads do not exist on `wasm32-unknown-unknown` (the layering of kind `os`, which depends on core crates only,
//! still holds). Nothing here sends anything anywhere (rule D3): what it writes is a file on this machine that a person
//! may send.

mod bundle;
mod dir_store;
mod force;
mod gpu_lost;
mod panic_hook;
mod recorder;
mod signal;
#[cfg(not(unix))]
#[path = "signal_other.rs"]
mod signal_sys;
// The one place with `unsafe`: calls of the C library, each with its reason (see the file).
#[cfg(unix)]
#[allow(unsafe_code)]
#[path = "signal_unix.rs"]
mod signal_sys;

pub use bundle::{
    Bundle, MAX_BUNDLE_BYTES, MAX_BUNDLE_LINES, MAX_BUNDLE_RUNS, build_bundle, build_bundle_with,
    write_bundle,
};
pub use dir_store::{DirStore, LIVE_WINDOW, MAX_LIVE_RUNS};
pub use force::ForceKind;
pub use gpu_lost::{GpuLossWatch, GpuReason, report_gpu_lost};
pub use panic_hook::{
    Clock, Outcome, PanicOptions, SharedFlight, install_panic_hook, report_panic,
};
pub use recorder::{DIR_VARIABLE, Recorder, RecorderConfig, default_dir, default_dir_from};
pub use signal::{SIGNAL_REPORT, SignalError, SignalGuard, install_signal_handler};
