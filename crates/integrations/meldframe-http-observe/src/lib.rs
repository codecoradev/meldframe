//! What an operator sees of the server (docs/operations.md, "Seeing what the server does"): one structured log line
//! for each request, and a few counters on a loopback listener that is off unless asked for.
//!
//! The log line is built from five fixed fields and nothing the caller wrote: the method (one of the standard names),
//! the route template the router matched (`/v1/files/{file}`, never the path), the status, the latency, and the kind of
//! the credential (`person`, `agent` or `anonymous`), with a request id the server made. A path, a query, a header, a
//! cookie, a body, a name or a subject is not a field and cannot become one without a change to [`access`]; the test
//! `tests/no_secrets.rs` sends each of them and reads the captured log. Only the events of this crate are written: the
//! events of a library (an HTTP stack, a database driver) are filtered out, so a library that logs a statement or a
//! header never reaches the output, whatever `MELDFRAME_LOG` says.

pub mod access;
pub mod log;
pub mod metrics;
pub mod serve;
pub mod settings;

pub use access::{PrincipalKind, apply, note_principal};
pub use log::{Capture, install, subscriber};
pub use metrics::{Metrics, Snapshot, Source};
pub use serve::{Limits, run, serve, serve_with};
pub use settings::{Format, Level, parse_format, parse_level, parse_listen};
