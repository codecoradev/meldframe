//! Every cap of the recorder in one place, so a test can hold each one at its boundary and a change shows in one diff.

/// Entries the in-memory ring of recent events and samples keeps. The newest [`REPORT_RECENT`] go into a report.
pub const RING_ENTRIES: usize = 256;
/// Bytes (of the encoded lines) the ring keeps.
pub const RING_BYTES: usize = 64 * 1024;
/// Recent entries a report carries at most (fewer when the report would pass [`MAX_REPORT_BYTES`]).
pub const REPORT_RECENT: usize = 64;
/// Fields one event may carry; more are dropped.
pub const MAX_FIELDS: usize = 8;
/// The longest build id kept, in characters: a short commit id, under the length at which the scrubber takes a run for a token.
pub const MAX_BUILD: usize = 16;
/// The longest text field, in characters, after it is made safe and scrubbed.
pub const MAX_TEXT: usize = 120;
/// The longest identifier field, in characters; a longer one, or one with a character outside `A-Za-z0-9._:-`, is
/// replaced by `[id]`.
pub const MAX_ID: usize = 64;
/// The longest line of the log or of a bundle, in bytes. A longer line is dropped, not cut (a cut could split a
/// secret from the name that gave it away).
pub const MAX_LINE: usize = 4 * 1024;
/// Lines the log of one run takes; the next are counted as dropped.
pub const MAX_LOG_LINES: usize = 10_000;
/// Bytes the log of one run takes.
pub const MAX_LOG_BYTES: usize = 1024 * 1024;
/// Reports one run writes; a further one is refused.
pub const MAX_REPORTS: usize = 8;
/// The longest report, in bytes.
pub const MAX_REPORT_BYTES: usize = 32 * 1024;
/// The longest the meta and end records of a run are, in bytes.
pub const MAX_META_BYTES: usize = 4 * 1024;
/// Everything one run may take on disk: the log, the reports and the two small records.
pub const MAX_RUN_BYTES: usize =
    MAX_LOG_BYTES + MAX_REPORTS * MAX_REPORT_BYTES + 2 * MAX_META_BYTES;
/// Runs kept on disk, the running one included.
pub const MAX_RUNS: usize = 10;
/// Bytes kept on disk for all runs, the running one included.
pub const MAX_TOTAL_BYTES: usize = 16 * 1024 * 1024;
/// The longest file a bundle takes in, in bytes.
pub const MAX_BUNDLE_FILE: usize = MAX_LOG_BYTES + MAX_META_BYTES;

const _: () = assert!(MAX_RUN_BYTES * MAX_RUNS <= 2 * MAX_TOTAL_BYTES);
const _: () = assert!(MAX_REPORT_BYTES > MAX_LINE);
