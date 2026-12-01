//! The file system behind a trait: runs are directories of a few named files.
//!
//! The os crate fills it with real files; [`MemStore`] fills it in memory for the tests of everything above.

use std::collections::BTreeMap;
use std::fmt;

use crate::limits::{MAX_RUN_BYTES, MAX_RUNS, MAX_TOTAL_BYTES};

/// A storage failure, as one line of text that names the operation and the kind of failure and never a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

/// The name of a run: `run-` and the start time as 20 digits, so that the names sort oldest first.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunId(String);

impl RunId {
    /// The run that started at `start_ms` (milliseconds since an epoch the caller chooses, rising from run to run).
    pub fn from_start(start_ms: u64) -> Self {
        RunId(format!("run-{start_ms:020}"))
    }

    /// A run name read back from storage; `None` for anything this crate did not write.
    pub fn parse(s: &str) -> Option<Self> {
        let digits = s.strip_prefix("run-")?;
        (digits.len() == 20 && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| RunId(s.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// True for the names a run's files may have: lowercase letters, digits, `-`, `_` and one `.`, at most 32 bytes, no
/// separator, no `..` and no name that Windows reserves (`con`, `nul`, ...). A store must refuse any other name, so that
/// no name can leave the run's directory.
pub fn valid_file_name(name: &str) -> bool {
    !reserved_on_windows(name)
        && !name.is_empty()
        && name.len() <= 32
        && name.matches('.').count() <= 1
        && !name.starts_with('.')
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
}

/// True for a name that Windows keeps for a device (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`), with or
/// without an extension: a file of that name cannot be made there.
fn reserved_on_windows(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("");
    matches!(stem, "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// A run on disk and what it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunInfo {
    pub id: RunId,
    pub bytes: u64,
}

/// A file of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub bytes: u64,
}

/// The storage the recorder writes to. A name that is not [`valid_file_name`] is refused with an error.
pub trait Store {
    /// Every run the store holds, in any order.
    fn runs(&self) -> Result<Vec<RunInfo>, StoreError>;
    /// A new, empty run; an error when it exists.
    fn create_run(&mut self, run: &RunId) -> Result<(), StoreError>;
    /// Replaces `name` in `run` with `data`.
    fn write(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError>;
    /// Adds `data` to the end of `name` in `run`, creating it.
    fn append(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError>;
    /// The whole of `name` in `run`.
    fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, StoreError>;
    /// The regular files of `run` (not a directory, not a link).
    fn files(&self, run: &RunId) -> Result<Vec<FileInfo>, StoreError>;
    /// Removes `run` and its files.
    fn delete_run(&mut self, run: &RunId) -> Result<(), StoreError>;
}

/// The runs to delete before a new one starts, oldest first: enough that at most [`MAX_RUNS`] runs remain once the
/// new one is there, and that the bytes left plus [`MAX_RUN_BYTES`] for the new one fit in [`MAX_TOTAL_BYTES`].
pub fn plan_retention(runs: &[RunInfo]) -> Vec<RunId> {
    plan_retention_except(runs, &[])
}

/// Like [`plan_retention`], for runs that could not be deleted (`stuck`): they stay in the count and in the bytes, and
/// the plan takes the next oldest runs in their place. A caller deletes the plan's first run, and asks again.
pub fn plan_retention_except(runs: &[RunInfo], stuck: &[RunId]) -> Vec<RunId> {
    let mut sorted: Vec<&RunInfo> = runs.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    let mut total: u64 = sorted.iter().map(|r| r.bytes).sum();
    let mut left = sorted.len();
    let mut out = Vec::new();
    for run in sorted {
        let over_count = left + 1 > MAX_RUNS;
        let over_bytes = total + MAX_RUN_BYTES as u64 > MAX_TOTAL_BYTES as u64;
        if !(over_count || over_bytes) {
            break;
        }
        if stuck.contains(&run.id) {
            continue;
        }
        out.push(run.id.clone());
        total -= run.bytes;
        left -= 1;
    }
    out
}

/// A store in memory.
#[derive(Debug, Clone, Default)]
pub struct MemStore {
    runs: BTreeMap<RunId, BTreeMap<String, Vec<u8>>>,
}

impl MemStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn run_mut(&mut self, run: &RunId) -> Result<&mut BTreeMap<String, Vec<u8>>, StoreError> {
        self.runs
            .get_mut(run)
            .ok_or_else(|| StoreError("no such run".into()))
    }
}

/// `Ok` for a name a store may use, the error every store gives for any other.
pub fn check_file_name(name: &str) -> Result<(), StoreError> {
    if valid_file_name(name) {
        Ok(())
    } else {
        Err(StoreError("file name refused".into()))
    }
}

impl Store for MemStore {
    fn runs(&self) -> Result<Vec<RunInfo>, StoreError> {
        Ok(self
            .runs
            .iter()
            .map(|(id, files)| RunInfo {
                id: id.clone(),
                bytes: files.values().map(|f| f.len() as u64).sum(),
            })
            .collect())
    }

    fn create_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        if self.runs.contains_key(run) {
            return Err(StoreError("run exists".into()));
        }
        self.runs.insert(run.clone(), BTreeMap::new());
        Ok(())
    }

    fn write(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        check_file_name(name)?;
        self.run_mut(run)?.insert(name.to_owned(), data.to_vec());
        Ok(())
    }

    fn append(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        check_file_name(name)?;
        self.run_mut(run)?
            .entry(name.to_owned())
            .or_default()
            .extend_from_slice(data);
        Ok(())
    }

    fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, StoreError> {
        check_file_name(name)?;
        self.runs
            .get(run)
            .and_then(|files| files.get(name))
            .cloned()
            .ok_or_else(|| StoreError("no such file".into()))
    }

    fn files(&self, run: &RunId) -> Result<Vec<FileInfo>, StoreError> {
        let files = self
            .runs
            .get(run)
            .ok_or_else(|| StoreError("no such run".into()))?;
        Ok(files
            .iter()
            .map(|(name, data)| FileInfo {
                name: name.clone(),
                bytes: data.len() as u64,
            })
            .collect())
    }

    fn delete_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        self.runs
            .remove(run)
            .map(|_| ())
            .ok_or_else(|| StoreError("no such run".into()))
    }
}
