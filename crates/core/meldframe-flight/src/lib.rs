//! The local flight recorder of rule D5 (E8.5.4): events, performance samples and crash reports of one run, kept with
//! caps and a retention rule, free of tokens and of the content of a file, and gathered into a support bundle when a
//! person asks. Portable (it builds for `wasm32-unknown-unknown`), with no I/O and no clock. Nothing is sent anywhere
//! (rule D3).
//!
//! This slice holds the first piece, the secret scrubber ([`scrub`]): the [`Scrubber`] removes a bearer token, an
//! `Authorization` header, the value of a key named like a secret, a URL's user, query and fragment, token-shaped runs
//! and the exact values a shell registers. The next slices add the typed events and the ring, the `Store` trait with
//! the retention rule, the run, the reports (a panic, a fatal signal, a lost GPU) and the support bundle; the os crate
//! `meldframe-flight-os` adds the directory store and the panic hook.

pub mod scrub;
mod scrub_json;
mod scrub_keys;
mod scrub_shape;
mod scrub_url;

pub use scrub::{REDACTED, Scrubber, scrub};
