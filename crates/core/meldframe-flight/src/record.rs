//! What the recorder keeps: typed events, performance samples and the build that wrote them.
//!
//! No free text has a place here but [`Value::Untrusted`], which is made safe, scrubbed and capped before it is kept.

use meldframe_protocol::valid_id;
use meldframe_text::{Profile, label, sanitize};
use serde_json::{Value as Json, json};

use crate::limits::{MAX_BUILD, MAX_FIELDS, MAX_ID, MAX_TEXT};
use crate::scrub::Scrubber;

/// What happened, from a closed list: a kind is never built from text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Start,
    Stop,
    Action,
    Effect,
    Connection,
    Frame,
    Notice,
    Error,
    Panic,
    Signal,
    GpuLost,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Start => "start",
            Kind::Stop => "stop",
            Kind::Action => "action",
            Kind::Effect => "effect",
            Kind::Connection => "connection",
            Kind::Frame => "frame",
            Kind::Notice => "notice",
            Kind::Error => "error",
            Kind::Panic => "panic",
            Kind::Signal => "signal",
            Kind::GpuLost => "gpu_lost",
        }
    }
}

/// One field value. The key of a field is a `&'static str` written in the source, so no name, text or content of a file
/// can become a key.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Count(u64),
    /// A word of the program (a variant name, a refusal code): static, so it cannot hold anything that arrived.
    Code(&'static str),
    /// An identifier the program was given (a file id, an actor). Kept only when it is at most [`MAX_ID`] ASCII characters of
    /// `A-Za-z0-9._:-` (`meldframe_protocol::valid_id`) and is not a secret by shape; otherwise it becomes `[id]`.
    /// Never a name: an id that passes is kept as given, in a report too, so a caller must not pass a file name, the
    /// name of a person or the title of a document as an id (`Q3-plan.fig` has the shape of one).
    Id(String),
    /// Text that came from outside (an error message of a library, a server's answer). Made safe with
    /// [`meldframe_text::label`], scrubbed and cut to [`MAX_TEXT`] characters. A node name or the text of a node is
    /// not an input of this crate: do not pass one.
    Untrusted(String),
    /// What `Untrusted` became. Only the recorder makes it.
    Text(String),
}

impl Value {
    pub fn id(s: impl Into<String>) -> Self {
        Value::Id(s.into())
    }

    pub fn untrusted(s: impl Into<String>) -> Self {
        Value::Untrusted(s.into())
    }

    /// The value as the recorder keeps it.
    pub(crate) fn kept(self, scrubber: &Scrubber) -> Value {
        match self {
            Value::Id(id) => Value::Id(id_or_marker(&id, scrubber)),
            Value::Untrusted(raw) | Value::Text(raw) => {
                Value::Text(safe_text(&raw, scrubber, MAX_TEXT))
            }
            other => other,
        }
    }

    /// The JSON of the value. Free text is an object with the one key `text`, so that a reader can tell it from a word of
    /// the program or an identifier, which are plain strings; with `hide_text` it is replaced by a marker that holds its
    /// length only.
    fn json(&self, hide_text: bool) -> Json {
        match self {
            Value::Untrusted(s) | Value::Text(s) if hide_text => {
                json!({"hidden": "text", "len": s.chars().count()})
            }
            Value::Bool(b) => json!(b),
            Value::Int(n) => json!(n),
            Value::Count(n) => json!(n),
            Value::Code(s) => json!(s),
            Value::Id(s) => json!(s),
            Value::Untrusted(s) | Value::Text(s) => json!({"text": s}),
        }
    }
}

/// `raw` made safe to show, scrubbed and cut to `max` characters.
///
/// The order is the point: the hidden characters go first, from the whole text and before any cut (a token that they
/// split into short pieces is one token again), then the scrub reads the whole cleaned text, and only then is it cut.
/// The cut text is scrubbed once more, because a cut can leave the start of something the whole text hid, and cut
/// again, because the marker is longer than a short secret.
pub(crate) fn safe_text(raw: &str, scrubber: &Scrubber, max: usize) -> String {
    let clean = sanitize(raw, Profile::Display);
    let scrubbed = scrubber.scrub(&clean);
    let cut = label(&scrubbed, max);
    label(&scrubber.scrub(&cut), max)
}

fn id_or_marker(id: &str, scrubber: &Scrubber) -> String {
    if valid_id(id, MAX_ID) && scrubber.scrub(id) == id {
        id.to_owned()
    } else {
        "[id]".to_owned()
    }
}

/// One thing that happened, at a tick the caller supplied (a monotonic count it owns: no clock is read here).
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub tick: u64,
    pub kind: Kind,
    pub fields: Vec<(&'static str, Value)>,
}

impl Event {
    pub fn new(tick: u64, kind: Kind) -> Self {
        Self {
            tick,
            kind,
            fields: Vec::new(),
        }
    }

    pub fn with(mut self, key: &'static str, value: Value) -> Self {
        if self.fields.len() < MAX_FIELDS {
            self.fields.push((key, value));
        }
        self
    }

    pub(crate) fn kept(self, scrubber: &Scrubber) -> Event {
        Event {
            fields: self
                .fields
                .into_iter()
                .take(MAX_FIELDS)
                .map(|(k, v)| (k, v.kept(scrubber)))
                .collect(),
            ..self
        }
    }

    pub(crate) fn json(&self) -> Json {
        self.to_json(false)
    }

    /// As [`Event::json`] with each free-text field replaced by a marker that holds its length, for a report; `None`
    /// when the event has no free text (the two would be equal).
    pub(crate) fn json_without_text(&self) -> Option<Json> {
        self.fields
            .iter()
            .any(|(_, v)| matches!(v, Value::Untrusted(_) | Value::Text(_)))
            .then(|| self.to_json(true))
    }

    fn to_json(&self, hide_text: bool) -> Json {
        let mut fields = serde_json::Map::new();
        for (key, value) in &self.fields {
            fields.insert((*key).to_owned(), value.json(hide_text));
        }
        json!({"t": "event", "tick": self.tick, "kind": self.kind.name(), "fields": fields})
    }
}

/// What a performance sample measures, from a closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    FrameUs,
    TickUs,
    HitUs,
    PendingOps,
    Nodes,
}

impl Metric {
    pub fn name(self) -> &'static str {
        match self {
            Metric::FrameUs => "frame_us",
            Metric::TickUs => "tick_us",
            Metric::HitUs => "hit_us",
            Metric::PendingOps => "pending_ops",
            Metric::Nodes => "nodes",
        }
    }
}

/// One measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub tick: u64,
    pub metric: Metric,
    pub value: u64,
}

impl Sample {
    pub(crate) fn json(&self) -> Json {
        json!({"t": "sample", "tick": self.tick, "metric": self.metric.name(), "value": self.value})
    }
}

/// Which build wrote a run: version, build id and platform. Each is an identifier of at most [`MAX_ID`] characters of
/// `A-Za-z0-9._+-`; one that is not becomes `[id]`. The build id is cut to its first [`MAX_BUILD`] characters (a short
/// commit id): a whole one is a run of 40 hexadecimal digits, which the scrubber would take for a token, here and again
/// in the bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    pub version: String,
    pub build: String,
    pub platform: String,
}

impl BuildInfo {
    pub fn new(version: &str, build: &str, platform: &str) -> Self {
        let keep = |s: &str| {
            let plain = !s.is_empty()
                && s.chars().count() <= MAX_ID
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'));
            if plain {
                s.to_owned()
            } else {
                "[id]".to_owned()
            }
        };
        Self {
            version: keep(version),
            build: keep(&build.chars().take(MAX_BUILD).collect::<String>()),
            platform: keep(platform),
        }
    }

    pub(crate) fn json(&self) -> Json {
        json!({"version": self.version, "build": self.build, "platform": self.platform})
    }
}
