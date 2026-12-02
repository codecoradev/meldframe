//! The system half of the fatal-signal handler: the Unix handler, and for every other system the same entry point, which says no.

// The one place with `unsafe`: calls of the C library, each with its reason (see the file).
#[cfg(unix)]
#[allow(unsafe_code)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::{install, raise_segv};

#[cfg(not(unix))]
mod other;
#[cfg(not(unix))]
pub(crate) use other::install;
