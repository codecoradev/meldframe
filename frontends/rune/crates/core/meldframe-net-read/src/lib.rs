//! What a shell's network half reads, with no platform in it: what a request is whatever carries it ([`request`]), the reading of a
//! snapshot ([`load`]) and the reading of a page of changes for the polling fallback ([`changes`]). `meldframe-net-core` builds the
//! routes and the connection on them and re-exports them, so a shell names one crate. It opens no socket and builds for every target.

pub mod changes;
pub mod load;
pub mod request;
