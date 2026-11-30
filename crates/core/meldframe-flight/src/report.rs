//! Report records: what a panic, a fatal signal and a lost GPU leave behind.
//!
//! Each carries the build, the run and the newest entries of the ring, and no content of a file.
//!
//! # The text of a panic
//!
//! The message of a panic is whatever the code that panicked formatted, and a `{:?}` of a node or of a request puts the
//! content of a file in it, which the scrubber cannot know. So a report keeps, by default, only the class of the
//! payload (`str`, `String` or other), its length, and where it happened ([`Payload::hidden`]). A build for developers
//! may keep the first line, scrubbed and cut to [`MAX_FIRST_LINE`] characters ([`Payload::with_first_line`]); the
//! choice is the caller's, made where the panic hook is installed, and it is one a person should see before it is on.

use meldframe_text::clip;
use serde_json::{Value as Json, json};

use crate::limits::MAX_TEXT;
use crate::record::{Kind, safe_text};
use crate::report_path::short_path;
use crate::scrub::Scrubber;

/// The longest first line of a payload kept, in characters.
pub const MAX_FIRST_LINE: usize = 120;
/// How much of a payload is read to find its first line, in bytes: the rest is not looked at.
const FIRST_LINE_READ: usize = 16 * 1024;

/// Where a panic happened, as the standard library gives it. The report keeps only a short form of `file` (see
/// `report_path`: the path inside one of our own crates, else the file name). The part above the crate directory
/// (a home directory, the directories of a build machine) is dropped, and a crate directory name is kept where the
/// path has this repository's shape, so a crate is shown under the name its author gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// What kind of value a panic carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadClass {
    /// A `&'static str`, as `panic!("literal")` gives.
    Str,
    /// A `String`, as `panic!("{}", x)` gives.
    String,
    /// Anything else (`panic_any`).
    Other,
}

impl PayloadClass {
    pub fn name(self) -> &'static str {
        match self {
            PayloadClass::Str => "str",
            PayloadClass::String => "string",
            PayloadClass::Other => "other",
        }
    }
}

/// What a report keeps of a panic's payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    class: PayloadClass,
    len: usize,
    first_line: Option<String>,
}

impl Payload {
    /// The class and the length of `text` in bytes, and nothing of the text. This is what a release build keeps.
    pub fn hidden(class: PayloadClass, text: &str) -> Self {
        Self {
            class,
            len: text.len(),
            first_line: None,
        }
    }

    /// As [`Payload::hidden`], and the first line of `text` too, to be scrubbed and cut to [`MAX_FIRST_LINE`] characters
    /// when the report is written. This is the one switch for a build for developers: it also keeps the name of the
    /// thread and the free text of the entries the report carries, which are hidden otherwise. Only for a build whose
    /// people know that a message can hold content of a file.
    pub fn with_first_line(class: PayloadClass, text: &str) -> Self {
        let line = text.lines().next().unwrap_or("");
        Self {
            class,
            len: text.len(),
            first_line: Some(clip(line, usize::MAX, FIRST_LINE_READ).to_owned()),
        }
    }

    pub fn class(&self) -> PayloadClass {
        self.class
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// True when the first line is kept.
    pub fn keeps_text(&self) -> bool {
        self.first_line.is_some()
    }

    fn json(&self, scrubber: &Scrubber) -> Json {
        let mut out = json!({"class": self.class.name(), "len": self.len});
        if let Some(line) = &self.first_line {
            out["firstLine"] = json!(safe_text(line, scrubber, MAX_FIRST_LINE));
        }
        out
    }
}

/// What a report is about.
#[derive(Debug, Clone, PartialEq)]
pub enum ReportKind {
    /// A panic: what is kept of its payload ([`Payload`]), where it happened and the thread: `main` or `other`, and
    /// the scrubbed name only when the payload keeps its first line. A panic hook that writes the report runs on the
    /// panicking thread and must not wait for a lock that thread may hold (see [`Flight::report`](crate::Flight::report)).
    Panic {
        payload: Payload,
        location: Option<Location>,
        thread: Option<String>,
    },
    /// A fatal signal, by number. The handler is the platform's: this crate only records what it is told.
    ///
    /// [`Flight::report`](crate::Flight::report) is not async-signal-safe (it formats text, builds JSON, allocates,
    /// does file I/O and needs `&mut self`), so a signal handler must not call it. A handler may only set an atomic
    /// flag, or `write(2)` a buffer it was given before, and the report is written by code that runs outside the
    /// handler (a thread that watches the flag, or the next start).
    Signal { number: i32 },
    /// A lost GPU or device. `reason` is a label that our own code chose and wrote in the source (`device_lost`): it
    /// is written to the report as it is, not scrubbed, so it must never be built from text that arrived (a driver
    /// message, a file name), and nothing here checks that.
    GpuLost { reason: &'static str },
}

impl ReportKind {
    pub fn name(&self) -> &'static str {
        self.event_kind().name()
    }

    pub(crate) fn event_kind(&self) -> Kind {
        match self {
            ReportKind::Panic { .. } => Kind::Panic,
            ReportKind::Signal { .. } => Kind::Signal,
            ReportKind::GpuLost { .. } => Kind::GpuLost,
        }
    }

    /// True when the report keeps free text: a panic whose payload keeps its first line, which a build for developers
    /// asks for. Every other report hides the free text of the entries it carries.
    pub(crate) fn keeps_text(&self) -> bool {
        matches!(self, ReportKind::Panic { payload, .. } if payload.keeps_text())
    }

    pub(crate) fn detail(&self, scrubber: &Scrubber) -> Json {
        match self {
            ReportKind::Panic {
                payload,
                location,
                thread,
            } => json!({
                "payload": payload.json(scrubber),
                "location": location.as_ref().map(|l| json!({
                    "file": short_path(&l.file, scrubber),
                    "line": l.line,
                    "column": l.column,
                })),
                "thread": thread.as_deref().map(|t| thread_json(t, payload.keeps_text(), scrubber)),
            }),
            ReportKind::Signal { number } => json!({"number": number}),
            ReportKind::GpuLost { reason } => json!({"reason": reason}),
        }
    }
}

/// The thread of a panic: `"main"` for the thread named `main`, `"other"` for any other name, and the scrubbed name
/// only when `keep` is set. A thread is named by program code, but a name can be built from what a person typed (the
/// file an export worker is working on), so by default it is a class and not text.
fn thread_json(name: &str, keep: bool, scrubber: &Scrubber) -> Json {
    if keep {
        json!(safe_text(name, scrubber, MAX_TEXT))
    } else if name == "main" {
        json!("main")
    } else {
        json!("other")
    }
}
