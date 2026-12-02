//! The support bundle: the reports, the event log and the build of the newest runs in one file that a person sends by
//! choice, with every free text left out.

use std::io::Write;
use std::path::Path;

use meldframe_flight::{BuildInfo, RunId, Scrubber, Store, StoreError};
use serde_json::{Map, Value, json};

use crate::dir_store::{fail, options};

/// The newest runs a bundle takes.
pub const MAX_BUNDLE_RUNS: usize = 3;
/// The most a bundle is, in bytes: what does not fit is left out and the bundle says so.
pub const MAX_BUNDLE_BYTES: usize = 2 * 1024 * 1024;
/// The newest lines of one run's event log a bundle takes at most.
pub const MAX_BUNDLE_LINES: usize = 1000;

/// A bundle as text, and what went into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    /// One JSON document.
    pub text: String,
    pub runs: usize,
    pub files: usize,
    /// Event lines that were left out because they were not a line the recorder writes.
    pub lines_dropped: usize,
    /// True when a cap left something out (a run past [`MAX_BUNDLE_RUNS`] does not count: that is the rule).
    pub truncated: bool,
}

/// The files of a run that a bundle reads, by name: its record, its end, its log, its numbered reports (`report-` and two
/// digits) and the report of a signal. Anything else in the directory is not ours: it is not read, and its name does not
/// go into the bundle.
fn is_ours(name: &str) -> bool {
    let numbered = name
        .strip_prefix("report-")
        .and_then(|n| n.strip_suffix(".json"))
        .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()));
    matches!(
        name,
        "meta.json" | "end.json" | "events.jsonl" | "report-signal.json"
    ) || numbered
}

/// The fields of a log line or a report whose string values are words of the program or checked identifiers, which the
/// scrubber reads by the rule for a known form (it does not take 24 letters and digits for a token there).
fn is_closed_field(key: &str, _value: &str) -> bool {
    matches!(
        key,
        "run"
            | "kind"
            | "t"
            | "metric"
            | "platform"
            | "version"
            | "build"
            | "class"
            | "reason"
            | "name"
    )
}

/// Builds the bundle of the newest runs of `store`: each file is read through `scrubber` as JSON (a line that is not
/// one JSON value, or that holds a number that would not survive, is left out), and then every free text is replaced by
/// its length: the text of a field marked as text in the log, the first line of a panic payload, and a thread name other
/// than `main`. A report is already without free text unless a build for developers wrote it; the bundle is stricter
/// than the report, so a bundle never holds any. It takes the newest [`MAX_BUNDLE_LINES`] lines of each log and at most
/// [`MAX_BUNDLE_BYTES`] bytes in all, reports first, then the run's record and end, then the log from its newest line.
///
/// The bundle is made in memory and written nowhere: [`write_bundle`] is the person's choice of a place. `build` is the
/// build that makes the bundle, which may not be the one that wrote the runs (each run has its own in its record).
pub fn build_bundle<S: Store>(
    store: &S,
    scrubber: &Scrubber,
    build: &BuildInfo,
) -> Result<Bundle, StoreError> {
    build_bundle_with(store, scrubber, build, MAX_BUNDLE_BYTES)
}

/// As [`build_bundle`] with a cap of `max_bytes` in place of [`MAX_BUNDLE_BYTES`], for a caller that wants less and for the
/// tests of the cap. A cap under about 300 bytes is under the size of the bundle's own head and is not kept.
pub fn build_bundle_with<S: Store>(
    store: &S,
    scrubber: &Scrubber,
    build: &BuildInfo,
    max_bytes: usize,
) -> Result<Bundle, StoreError> {
    let mut runs = store.runs()?;
    runs.sort_by(|a, b| b.id.cmp(&a.id));
    let head = json!({"schema": 1, "kind": "support_bundle", "build": {"version": build.version, "build": build.build, "platform": build.platform}});
    let mut budget = Budget {
        left: max_bytes.saturating_sub(head.to_string().len() + 64),
        truncated: false,
    };
    let (mut out_runs, mut files, mut dropped) = (Vec::new(), 0, 0);
    for info in runs.iter().take(MAX_BUNDLE_RUNS) {
        let entry = bundle_run(
            store,
            scrubber,
            &info.id,
            &mut budget,
            &mut dropped,
            &mut files,
        )?;
        out_runs.push(entry);
    }
    let mut doc = head;
    doc["runs"] = Value::Array(out_runs.clone());
    doc["truncated"] = json!(budget.truncated);
    doc["linesDropped"] = json!(dropped);
    Ok(Bundle {
        text: doc.to_string(),
        runs: out_runs.len(),
        files,
        lines_dropped: dropped,
        truncated: budget.truncated,
    })
}

struct Budget {
    left: usize,
    truncated: bool,
}

impl Budget {
    /// Takes `n` bytes if they are there.
    fn take(&mut self, n: usize) -> bool {
        if n <= self.left {
            self.left -= n;
            true
        } else {
            self.truncated = true;
            false
        }
    }
}

fn bundle_run<S: Store>(
    store: &S,
    scrubber: &Scrubber,
    run: &RunId,
    budget: &mut Budget,
    dropped: &mut usize,
    count: &mut usize,
) -> Result<Value, StoreError> {
    let mut names: Vec<String> = store
        .files(run)?
        .into_iter()
        .map(|f| f.name)
        .filter(|n| is_ours(n))
        .collect();
    // Reports first, then the record and the end, then the log (it is the one that can be cut).
    names.sort_by_key(|n| (n == "events.jsonl", !n.starts_with("report-"), n.clone()));
    let mut files = Vec::new();
    budget.take(run.as_str().len() + 32);
    for name in names {
        let entry = match store
            .read(run, &name)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
        {
            None => json!({"name": name, "skipped": "unreadable"}),
            Some(text) if name == "events.jsonl" => {
                log_entry(&name, &text, scrubber, budget, dropped)
            }
            Some(text) => match scrubber
                .scrub_json_line(&text, &is_closed_field)
                .and_then(|t| serde_json::from_str(&t).ok())
            {
                Some(mut v) => {
                    strip_text(&mut v);
                    json!({"name": name, "json": v})
                }
                None => json!({"name": name, "skipped": "unsafe"}),
            },
        };
        if budget.take(entry.to_string().len() + 1) {
            *count += 1;
            files.push(entry);
        }
    }
    Ok(json!({"run": run.as_str(), "files": files}))
}

/// The newest lines of the log that are lines of the recorder, scrubbed and stripped of text, as many as the budget holds.
fn log_entry(
    name: &str,
    text: &str,
    scrubber: &Scrubber,
    budget: &mut Budget,
    dropped: &mut usize,
) -> Value {
    let mut kept: Vec<Value> = Vec::new();
    let mut used = 0;
    for line in text.lines().rev().take(MAX_BUNDLE_LINES) {
        match scrubber
            .scrub_json_line(line, &is_closed_field)
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            Some(mut v) => {
                strip_text(&mut v);
                let size = v.to_string().len() + 1;
                if used + size > budget.left.saturating_sub(64) {
                    budget.truncated = true;
                    break;
                }
                used += size;
                kept.push(v);
            }
            None => *dropped += 1,
        }
    }
    if text.lines().count() > MAX_BUNDLE_LINES {
        budget.truncated = true;
    }
    kept.reverse();
    json!({"name": name, "lines": kept})
}

/// Replaces every free text in `value` by `{"hidden": "text", "len": n}`: an object with the one key `text` (the log's mark),
/// a `firstLine`, and a `thread` that is not `main` or `other`.
fn strip_text(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let (1, Some(Value::String(s))) = (map.len(), map.get("text")) {
                *value = hidden(s);
                return;
            }
            for (key, v) in map.iter_mut() {
                match (key.as_str(), &*v) {
                    ("firstLine", Value::String(s)) => *v = hidden(s),
                    ("thread", Value::String(s)) if s != "main" && s != "other" => {
                        *v = json!("other")
                    }
                    _ => strip_text(v),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_text),
        _ => {}
    }
}

fn hidden(s: &str) -> Value {
    let mut m = Map::new();
    m.insert("hidden".into(), json!("text"));
    m.insert("len".into(), json!(s.chars().count()));
    Value::Object(m)
}

/// Writes `bundle` to `path`, a new file private to the person: it never replaces a file and never follows a link at
/// the path, and it is a place the person chose (a bundle is sent by the person, never by the program: rule D3).
pub fn write_bundle(path: &Path, bundle: &Bundle) -> Result<(), StoreError> {
    let mut file = options()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| fail("create the bundle file", &e))?;
    file.write_all(bundle.text.as_bytes()).map_err(|e| {
        let _ = std::fs::remove_file(path);
        fail("write the bundle file", &e)
    })?;
    file.sync_all()
        .map_err(|e| fail("write the bundle file", &e))
}
