//! The local flight recorder of rule D5 (E8.5.4): events, performance samples and crash reports of one run, kept with
//! caps and a retention rule, and gathered into a support bundle when a person asks. Portable (it builds for
//! `wasm32-unknown-unknown`), with no I/O and no clock: the file system is the [`Store`] trait and the time is a tick the
//! caller passes in. Nothing is sent anywhere (rule D3).
//!
//! # What keeps secrets and file content out, and what does not
//!
//! The protection is in the design: an event carries typed fields only (a closed kind, static keys, numbers, booleans,
//! words of the program, checked identifiers), and the one place free text can enter is `Value::Untrusted`, which is
//! made safe, scrubbed and cut to a short length. A node name or the text of a design is not an input of this crate.
//!
//! A report goes further, because it is the file a person sends: by default it carries no free text at all. The message
//! of a panic is reduced to its class and length, the name of a thread to `main` or `other`, and each
//! [`Value::Untrusted`] of the newest entries to a marker that holds its length; only numbers, booleans, words of the
//! program ([`Value::Code`]) and checked identifiers ([`Value::Id`]) are kept. A build for developers turns all three
//! back on with one switch, a panic payload made with [`Payload::with_first_line`]; a signal or a lost GPU never keeps
//! free text. The log of the run (`events.jsonl`) keeps the scrubbed text of an event, as before, but marks it: a free
//! text field is `{"text": "..."}` and a word of the program or an identifier is a plain string, so that a reader (the
//! support bundle) can leave the text out without guessing. An identifier is kept as given, so it is never a name: a
//! caller must not pass a file name, a person or a document title as a [`Value::Id`].
//!
//! The [`Scrubber`] is a best-effort filter behind that, not a proof. It is not promised to find: a secret that has no
//! known prefix, no long mixed run of letters and digits and no secret-named key (`token`, `password`, ...) before it,
//! such as a short password inside a sentence; an unquoted value that contains a delimiter (a comma inside it ends it
//! there, and the rest stays); a look-alike letter that is not a full-width ASCII form (Cyrillic, circled); the keys of a JSON
//! line (only its string values are read); and a secret split by anything other than the hidden characters that are
//! removed first. It can also take a harmless long identifier with a digit for a token. A caller that knows a value is
//! secret registers it as a literal ([`Scrubber::add_literal`]), which is exact.
//!
//! # Pieces
//!
//! - [`scrub`]: the [`Scrubber`].
//! - [`record`]: [`Event`] (a closed [`Kind`], static field keys, typed [`Value`]s), [`Sample`] and [`BuildInfo`]. The
//!   only free text is [`Value::Untrusted`], made safe with `meldframe_text::label`, scrubbed and cut to
//!   [`limits::MAX_TEXT`] characters.
//! - [`Flight`]: one run over a [`Store`]: a ring of the newest entries, a capped log, and [`ReportKind`] reports (a
//!   panic, a fatal signal, a lost GPU) with the build, the run and the newest entries. A panic report keeps the class
//!   and the length of the message and not the message (it can hold the content of a file, which no scrubber can
//!   know); a build for developers may keep its scrubbed first line ([`Payload::with_first_line`]). The source path
//!   keeps the crate directory and the path inside it (`meldframe-flight/src/foo/mod.rs`) only for a crate that has the
//!   shape of this repository's own (`crates/<kind>/meldframe-*`, and the like, in `report_path`); any other path is
//!   cut to the file name and the `src`, `tests`, `benches`, `examples` or `bin` directory it is in. The part above the
//!   crate directory (a home directory, the directories of a build machine) is dropped; a crate directory name is kept
//!   where the path has this repository's shape, so a crate is shown under the name its author gave it.
//! - [`plan_retention`]: which runs to delete before a new one starts (number and total size, oldest first).
//!
//! The next slices add the support bundle; the os crate
//! `meldframe-flight-os` adds the directory store and the panic hook.

pub mod flight;
pub mod limits;
pub mod record;
pub mod report;
mod report_path;
pub mod ring;
pub mod scrub;
mod scrub_json;
mod scrub_keys;
mod scrub_shape;
mod scrub_url;
mod scrub_value;
pub mod store;

pub use flight::{END_FILE, Flight, LOG_FILE, META_FILE, SCHEMA, report_file};
pub use record::{BuildInfo, Event, Kind, Metric, Sample, Value};
pub use report::{Location, Payload, PayloadClass, ReportKind};
pub use ring::Ring;
pub use scrub::{REDACTED, Scrubber, scrub};
pub use store::{
    FileInfo, MemStore, RunId, RunInfo, Store, StoreError, check_file_name, plan_retention,
    plan_retention_except, valid_file_name,
};
