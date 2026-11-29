//! The local flight recorder of rule D5 (E8.5.4): events, performance samples and crash reports of one run, kept with
//! caps and a retention rule, and gathered into a support bundle when a person asks. Portable (it builds for
//! `wasm32-unknown-unknown`), with no I/O and no clock. Nothing is sent anywhere (rule D3).
//!
//! # What keeps secrets and file content out, and what does not
//!
//! The protection is in the design: an event carries typed fields only (a closed kind, static keys, numbers, booleans,
//! words of the program, checked identifiers), and the one place free text can enter is `Value::Untrusted`, which is
//! made safe, scrubbed and cut to a short length. A node name or the text of a design is not an input of this crate.
//!
//! The [`Scrubber`] is a best-effort filter behind that, not a proof. It is not promised to find: a secret that has no
//! known prefix, no long mixed run of letters and digits and no secret-named key (`token`, `password`, ...) before it,
//! such as a short password inside a sentence; an unquoted value that contains a delimiter (a comma inside it ends it
//! there, and the rest stays); a look-alike letter that is not a full-width ASCII form (Cyrillic, circled); the keys of a JSON
//! line (only its string values are read); and a secret split by anything other than the hidden characters that are
//! removed first. It can also take a harmless long identifier with a digit for a token. A caller that knows a value is
//! secret registers it as a literal ([`Scrubber::add_literal`]), which is exact.
//!
//! This slice holds the first piece, the scrubber ([`scrub`]). The next slices add the typed events and the ring, the
//! `Store` trait with the retention rule, the run, the reports and the support bundle; the os crate
//! `meldframe-flight-os` adds the directory store and the panic hook.

pub mod scrub;
mod scrub_json;
mod scrub_keys;
mod scrub_shape;
mod scrub_url;
mod scrub_value;

pub use scrub::{REDACTED, Scrubber, scrub};
