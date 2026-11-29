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
//!   is cut to the file, its `src` directory and our crate directory, so a user's home directory is not in it.
//! - [`plan_retention`]: which runs to delete before a new one starts (number and total size, oldest first).
//! - [`bundle`]: the files of one run scrubbed again, as JSON lines by their string values (so that every line parses and
//!   its keys stay), with a manifest. A line that is not JSON, or is over the cap of its file, is left out.
//!
//! # What is not here, and who does it
//!
//! The os crate `meldframe-flight-os` holds the directory store, the panic hook and the bundle folder. The desktop shell
//! (`frontends/rune/apps/desktop`) starts the recorder in `main`, installs the hook, sends the app's own events (the
//! actions it sends, the effects it carries out, `AppState::connection` changes) and samples (the tick cost), and
//! answers a "Save support bundle" command. A lost GPU is reported by the shell when Rune or wgpu tells it (a device lost
//! callback: it needs the real window), and a fatal signal by a platform handler. Neither exists yet.

pub mod bundle;
pub mod flight;
pub mod limits;
mod marker;
pub mod record;
pub mod report;
pub mod ring;
pub mod scrub;
mod scrub_json;
mod scrub_keys;
mod scrub_shape;
mod scrub_url;
mod scrub_value;
pub mod store;

pub use bundle::{Bundle, BundleFile, MANIFEST_FILE, bundle, latest_run};
pub use flight::{END_FILE, Flight, LOG_FILE, META_FILE, SCHEMA, report_file};
pub use marker::REDACTED;
pub use record::{BuildInfo, Event, Kind, Metric, Sample, Value};
pub use report::{Location, Payload, PayloadClass, ReportKind};
pub use ring::Ring;
pub use scrub::{Scrubber, scrub};
pub use store::{
    FileInfo, MemStore, RunId, RunInfo, Store, StoreError, check_file_name, plan_retention,
    plan_retention_except, valid_file_name,
};
