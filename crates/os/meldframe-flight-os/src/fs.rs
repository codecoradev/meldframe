//! The directory store: one folder for the recorder, one folder in it for each run, a few named files in each.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use meldframe_flight::{FileInfo, RunId, RunInfo, Store, StoreError, check_file_name};

use crate::fs_open::{How, create_dir, create_dir_all, open};

/// A [`Store`] on a directory. Every name that reaches the disk is a [`RunId`] or passes `valid_file_name`, so no path
/// leaves the folder. Folders are made with mode 0700 and files with 0600 on Unix. A link is never followed: a run
/// folder that is a link is not a run, a file that is a link is not read or written (the system refuses it at the
/// open, see [`crate::fs_open`]), and a delete removes a link and not what it points to. What is not covered: a link
/// swapped in for a run folder between the check of the folder and the open of a file in it, by a process that can
/// write in the store's own folder, which holds the owner's files only.
#[derive(Debug, Clone)]
pub struct FsStore {
    root: PathBuf,
}

/// An error as one line: the operation and the kind of failure, never a path (a path holds a user name).
fn fail(op: &str, e: &std::io::Error) -> StoreError {
    StoreError(format!("{op}: {:?}", e.kind()))
}

impl FsStore {
    /// A store in `root`, which is created with its parents when it is not there.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        create_dir_all(&root).map_err(|e| fail("open", &e))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The run folders that cannot be read. They are listed by [`Store::runs`] with no bytes (so the retention rule can
    /// try to delete them) and the recorder says how many there were.
    pub fn unreadable_runs(&self) -> Vec<RunId> {
        self.run_ids()
            .into_iter()
            .filter(|id| fs::read_dir(self.dir(id)).is_err())
            .collect()
    }

    fn dir(&self, run: &RunId) -> PathBuf {
        self.root.join(run.as_str())
    }

    /// The folder of `run`, when it is a folder and not a link.
    fn run_dir(&self, run: &RunId) -> Result<PathBuf, StoreError> {
        let dir = self.dir(run);
        match fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => Ok(dir),
            Ok(_) => Err(StoreError("run folder is not a folder".into())),
            Err(e) => Err(fail("run_dir", &e)),
        }
    }

    /// The runs of the folder that are folders (not links, not files) with a name of ours.
    fn run_ids(&self) -> Vec<RunId> {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().to_str().and_then(RunId::parse))
            .collect()
    }
}

impl Store for FsStore {
    fn runs(&self) -> Result<Vec<RunInfo>, StoreError> {
        fs::read_dir(&self.root).map_err(|e| fail("runs", &e))?;
        Ok(self
            .run_ids()
            .into_iter()
            .map(|id| {
                let bytes = self
                    .files(&id)
                    .map_or(0, |f| f.iter().map(|f| f.bytes).sum());
                RunInfo { id, bytes }
            })
            .collect())
    }

    fn create_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        create_dir(&self.dir(run)).map_err(|e| fail("create_run", &e))
    }

    fn write(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        check_file_name(name)?;
        let path = self.run_dir(run)?.join(name);
        open(&path, How::Replace)
            .and_then(|mut f| f.write_all(data))
            .map_err(|e| fail("write", &e))
    }

    fn append(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        check_file_name(name)?;
        let path = self.run_dir(run)?.join(name);
        open(&path, How::Append)
            .and_then(|mut f| f.write_all(data))
            .map_err(|e| fail("append", &e))
    }

    fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, StoreError> {
        check_file_name(name)?;
        let path = self.run_dir(run)?.join(name);
        let mut data = Vec::new();
        open(&path, How::Read)
            .and_then(|mut f| f.read_to_end(&mut data))
            .map_err(|e| fail("read", &e))?;
        Ok(data)
    }

    fn files(&self, run: &RunId) -> Result<Vec<FileInfo>, StoreError> {
        let mut out = Vec::new();
        for entry in fs::read_dir(self.run_dir(run)?)
            .map_err(|e| fail("files", &e))?
            .flatten()
        {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            let name = entry.file_name().to_str().map(str::to_owned);
            if let (true, Some(name)) = (meta.is_file(), name) {
                out.push(FileInfo {
                    name,
                    bytes: meta.len(),
                });
            }
        }
        Ok(out)
    }

    /// Removes the run folder with everything in it, stray folders included. `remove_dir_all` removes a link and not
    /// what it points to, and the folder is checked not to be a link first.
    fn delete_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        let dir = self.run_dir(run)?;
        fs::remove_dir_all(dir).map_err(|e| fail("delete_run", &e))
    }
}
