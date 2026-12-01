//! `DirStore`: the runs of the flight recorder as directories of a few named files under one root.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use meldframe_flight::limits::MAX_BUNDLE_FILE;
use meldframe_flight::{
    FileInfo, RunId, RunInfo, Store, StoreError, check_file_name, valid_file_name,
};

/// A [`Store`] over a directory: `<root>/<run>/<file>`. On Unix the directories are made `0700` and the files `0600`,
/// because a report is the file a person may send and nobody else on the machine has a reason to read it.
///
/// Every name is checked before it reaches the file system ([`check_file_name`], [`RunId::parse`]), and an error names the
/// operation and the kind of failure and never a path.
///
/// What holds about links, exactly: a write puts its data in a new file made with `create_new` after removing whatever was
/// at the temporary name (a link there is removed, not followed) and renames it over the target (a link at the target is
/// replaced, not followed); an append and a read open with `O_NOFOLLOW` (on Unix), so a link at the file is refused; a
/// run directory that is a link is refused by a check before the open, and between that check and the open there is a
/// window in which a person with write access to the root could swap it, so the root is as safe as its owner keeps it: a
/// store is for a directory that only this person can write. An existing root keeps its mode (it may be a directory the
/// person chose); what the store makes inside it is `0700` and `0600`.
#[derive(Debug, Clone)]
pub struct DirStore {
    root: PathBuf,
}

impl DirStore {
    /// A store under `root`, which is created (with its parents) when it does not exist.
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        builder()
            .create(&root)
            .map_err(|e| fail("create the directory", &e))?;
        Ok(Self { root })
    }

    /// Where `run` is (or will be) on disk. For the signal handler, which has to open a file by path; it is not for
    /// anything that could end up in a report or an error message.
    pub fn run_path(&self, run: &RunId) -> PathBuf {
        self.root.join(run.as_str())
    }

    fn run_dir(&self, run: &RunId) -> Result<PathBuf, StoreError> {
        // A `RunId` can only be made by `from_start` and `parse`, so its name is `run-` and 20 digits: no separator.
        let dir = self.root.join(run.as_str());
        match fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => Ok(dir),
            Ok(_) => Err(StoreError("run is not a directory".into())),
            Err(e) => Err(fail("open the run", &e)),
        }
    }

    fn file_path(&self, run: &RunId, name: &str) -> Result<PathBuf, StoreError> {
        check_file_name(name)?;
        Ok(self.run_dir(run)?.join(name))
    }
}

pub(crate) fn fail(op: &str, e: &io::Error) -> StoreError {
    StoreError(format!("{op} failed: {}", e.kind()))
}

fn builder() -> DirBuilder {
    let mut b = DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b
}

pub(crate) fn options() -> OpenOptions {
    let mut o = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o
}

/// `options` that refuse to open a link at the last part of the path (O_NOFOLLOW); on other systems they are unchanged.
fn no_follow(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(options, libc::O_NOFOLLOW);
    options
}

/// True when `path` exists and is a link (to anything).
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

impl Store for DirStore {
    fn runs(&self) -> Result<Vec<RunInfo>, StoreError> {
        let entries = fs::read_dir(&self.root).map_err(|e| fail("list the runs", &e))?;
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let Some(id) = entry.file_name().to_str().and_then(RunId::parse) else {
                continue;
            };
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let bytes = self
                .files(&id)
                .map_or(0, |f| f.iter().map(|i| i.bytes).sum());
            out.push(RunInfo { id, bytes });
        }
        Ok(out)
    }

    fn create_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        let dir = self.root.join(run.as_str());
        let mut b = builder();
        b.recursive(false);
        b.create(&dir).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => StoreError("run exists".into()),
            _ => fail("create the run", &e),
        })
    }

    fn write(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        let path = self.file_path(run, name)?;
        // A name with one dot more than a valid name can have, so it is never a file of the run: a write that stops
        // half way leaves this and not a torn report, and `rename` replaces the target (a link is replaced, not followed).
        let part = path.with_file_name(format!("{name}.part"));
        let result = (|| {
            // What is at the temporary name is removed first (a link is removed, not followed; a stale half file goes), and
            // the new file is made with `create_new` (O_EXCL), which fails on anything that is there, link or not.
            match fs::remove_file(&part) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            let mut file = options().write(true).create_new(true).open(&part)?;
            file.write_all(data)?;
            file.sync_all()?;
            fs::rename(&part, &path)
        })();
        result.map_err(|e| {
            let _ = fs::remove_file(&part);
            fail("write the file", &e)
        })
    }

    fn append(&mut self, run: &RunId, name: &str, data: &[u8]) -> Result<(), StoreError> {
        let path = self.file_path(run, name)?;
        if is_link(&path) {
            return Err(StoreError("file is a link".into()));
        }
        let mut file = no_follow(options().append(true).create(true))
            .open(&path)
            .map_err(|e| fail("append to the file", &e))?;
        file.write_all(data)
            .map_err(|e| fail("append to the file", &e))
    }

    fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, StoreError> {
        let path = self.file_path(run, name)?;
        let meta = fs::symlink_metadata(&path).map_err(|e| fail("read the file", &e))?;
        if !meta.is_file() {
            return Err(StoreError("file is not a regular file".into()));
        }
        let mut out = Vec::new();
        let limit = MAX_BUNDLE_FILE as u64 + 1;
        no_follow(OpenOptions::new().read(true))
            .open(&path)
            .and_then(|f| f.take(limit).read_to_end(&mut out))
            .map_err(|e| fail("read the file", &e))?;
        if out.len() as u64 >= limit {
            return Err(StoreError("file is too large".into()));
        }
        Ok(out)
    }

    fn files(&self, run: &RunId) -> Result<Vec<FileInfo>, StoreError> {
        let dir = self.run_dir(run)?;
        let mut out = Vec::new();
        for entry in fs::read_dir(dir)
            .map_err(|e| fail("list the files", &e))?
            .flatten()
        {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else { continue };
            // `DirEntry::metadata` does not follow a link, so a link is not a file here.
            if meta.is_file() && valid_file_name(&name) {
                out.push(FileInfo {
                    name,
                    bytes: meta.len(),
                });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn delete_run(&mut self, run: &RunId) -> Result<(), StoreError> {
        let dir = self.run_dir(run)?;
        fs::remove_dir_all(dir).map_err(|e| fail("delete the run", &e))
    }
}
