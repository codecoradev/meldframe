//! The operating-system half of the local flight recorder (E8.5.4, rule D5), native only.
//!
//! `meldframe-flight` holds the rules (events, reports, caps, retention) and no I/O; this crate fills its `Store` trait
//! with real directories ([`DirStore`]), installs the panic hook ([`install_panic_hook`]) and, in the next slices, the
//! fatal-signal handler, takes the report of a lost GPU and builds the support bundle. It sits in the Rune workspace
//! beside `meldframe-net`, because the desktop shell is its only user, and it is not portable: `std::fs`, signals and
//! threads do not exist on `wasm32-unknown-unknown` (the layering of kind `os`, which depends on core crates only,
//! still holds).
//! Nothing here sends anything anywhere (rule D3): what it writes is a file on this machine that a person may send.

mod dir_store;
mod panic_hook;

pub use dir_store::DirStore;
pub use panic_hook::{
    Clock, Outcome, PanicOptions, SharedFlight, install_panic_hook, report_panic,
};
