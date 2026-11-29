//! The support bundle: the files of one run, scrubbed again, with a manifest of what is in it. It is built only when a
//! person asks for it, and nothing here sends it anywhere: the person sends it, or does not.

use serde_json::json;

use crate::flight::{END_FILE, LOG_FILE, META_FILE, SCHEMA};
use crate::limits::{MAX_BUILD, MAX_BUNDLE_FILE, MAX_LINE, MAX_META_BYTES, MAX_REPORT_BYTES};
use crate::record::{Kind, Metric, is_build_id};
use crate::scrub::Scrubber;
use crate::store::{RunId, Store, StoreError};

/// The name of the manifest in a bundle.
pub const MANIFEST_FILE: &str = "manifest.json";

/// What a person is told about the bundle, in the bundle.
const STATEMENT: &str = "Written on request from the local flight recorder. Nothing was sent. It holds events, \
performance numbers and crash reports of one run, with anything shaped like a token or a password removed. It holds \
no file content, node name or text of a design.";

/// One file of a bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// The files to put in a folder, the manifest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub run: RunId,
    pub files: Vec<BundleFile>,
}

/// The newest run in `store`.
pub fn latest_run<S: Store>(store: &S) -> Result<Option<RunId>, StoreError> {
    Ok(store.runs()?.into_iter().map(|r| r.id).max())
}

fn is_recorder_file(name: &str) -> bool {
    matches!(name, META_FILE | END_FILE | LOG_FILE)
        || name
            .strip_prefix("report-")
            .and_then(|n| n.strip_suffix(".json"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The bundle of `run`. Only the files the recorder writes go in (a stray file in the folder does not), a file that is
/// too big or not text is listed as skipped, and every line is scrubbed again (a secret that reached a log by mistake
/// goes here) as a JSON line, by its string values ([`Scrubber::scrub_json_line`]), so that what comes out parses
/// and keeps its keys. A line that is not JSON, or is longer than its file's line cap ([`MAX_LINE`] for the log,
/// [`MAX_REPORT_BYTES`] for a report, [`MAX_META_BYTES`] for the two records), is left out whole and counted.
pub fn bundle<S: Store>(store: &S, scrubber: &Scrubber, run: &RunId) -> Result<Bundle, StoreError> {
    let mut names = store.files(run)?;
    names.sort_by(|a, b| a.name.cmp(&b.name));
    let mut files = Vec::new();
    let mut listed = Vec::new();
    let mut skipped = Vec::new();
    for info in names {
        if !is_recorder_file(&info.name) {
            skipped.push(json!({"name": "(unlisted)", "why": "not a recorder file"}));
            continue;
        }
        if info.bytes > MAX_BUNDLE_FILE as u64 {
            skipped.push(json!({"name": info.name, "why": "too large"}));
            continue;
        }
        let Ok(text) = String::from_utf8(store.read(run, &info.name)?) else {
            skipped.push(json!({"name": info.name, "why": "not text"}));
            continue;
        };
        let (data, lines, scrubbed, dropped) = scrub_lines(&text, scrubber, line_cap(&info.name));
        listed.push(json!({
            "name": info.name, "bytes": data.len(), "lines": lines,
            "scrubbedLines": scrubbed, "droppedLines": dropped,
        }));
        files.push(BundleFile {
            name: info.name,
            data: data.into_bytes(),
        });
    }
    let manifest = json!({
        "schema": SCHEMA, "run": run.as_str(), "statement": STATEMENT,
        "files": listed, "skipped": skipped,
    });
    files.insert(
        0,
        BundleFile {
            name: MANIFEST_FILE.to_owned(),
            data: manifest.to_string().into_bytes(),
        },
    );
    Ok(Bundle {
        run: run.clone(),
        files,
    })
}

/// The longest line a file of the recorder has: a report is one line of up to [`MAX_REPORT_BYTES`].
fn line_cap(name: &str) -> usize {
    match name {
        LOG_FILE => MAX_LINE,
        META_FILE | END_FILE => MAX_META_BYTES,
        _ => MAX_REPORT_BYTES,
    }
}

/// The values the recorder writes from a closed list or a checked form, which a scan for token shapes would take for
/// tokens (a run id is 24 letters and digits): kept as they are when they have that form. Everything else is scrubbed.
/// A line planted by hand with such a key and a secret that has the form (a hexadecimal run as a platform) is not
/// found; that is the line of a hand, not a mistake of the recorder.
fn is_fixed(key: &str, value: &str) -> bool {
    match key {
        "run" => RunId::parse(value).is_some(),
        "version" | "platform" => is_build_id(value),
        "build" => is_build_id(value) && value.chars().count() <= MAX_BUILD,
        "kind" => Kind::ALL.iter().any(|k| k.name() == value),
        "metric" => Metric::ALL.iter().any(|m| m.name() == value),
        "t" => matches!(value, "event" | "sample"),
        _ => false,
    }
}

/// `text` with each line scrubbed as JSON: the text, the lines kept, the lines that changed and the lines left out.
fn scrub_lines(text: &str, scrubber: &Scrubber, cap: usize) -> (String, usize, usize, usize) {
    let (mut out, mut kept, mut changed, mut dropped) = (String::new(), 0, 0, 0);
    for line in text.lines() {
        let clean = if line.len() >= cap {
            None
        } else {
            scrubber.scrub_json_line(line, &is_fixed)
        };
        let Some(clean) = clean else {
            dropped += 1;
            continue;
        };
        // A line the recorder wrote is written by `serde_json`, so it comes back the same unless something changed.
        changed += usize::from(clean != line);
        out.push_str(&clean);
        out.push('\n');
        kept += 1;
    }
    (out, kept, changed, dropped)
}
