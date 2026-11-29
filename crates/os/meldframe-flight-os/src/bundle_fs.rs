//! The support bundle as a folder.

use std::path::{Path, PathBuf};

use meldframe_flight::{
    MANIFEST_FILE, RunId, Scrubber, StoreError, bundle, latest_run, valid_file_name,
};

use crate::fs::FsStore;
use crate::fs_open::{How, create_dir, open};
use crate::recorder::{Recorder, scrubber_of};

/// Writes the bundle of the newest run in `store_dir` (the highest id, which is the latest start by the clock) into the
/// new folder `out`, and returns the path of its manifest. It is the person's command: nothing calls it on its own.
/// A caller that has a recorder asks it for its own run ([`crate::Recorder::write_bundle`]), because another process
/// may have started a later one. `secrets` are the literals to remove as well, and one that cannot be kept is an error.
pub fn write_bundle(store_dir: &Path, out: &Path, secrets: &[&str]) -> Result<PathBuf, StoreError> {
    let scrubber = scrubber_of(secrets)?;
    let store = FsStore::open(store_dir)?;
    let run = latest_run(&store)?.ok_or_else(|| StoreError("bundle: no run recorded".into()))?;
    write_run_bundle(store_dir, out, &scrubber, &run)
}

/// Writes the bundle of `run` into the new folder `out`: it must not exist (so nothing is overwritten), the folder is
/// made with the owner's permissions only and so are its files, and nothing is written when the run cannot be bundled.
pub fn write_run_bundle(
    store_dir: &Path,
    out: &Path,
    scrubber: &Scrubber,
    run: &RunId,
) -> Result<PathBuf, StoreError> {
    let store = FsStore::open(store_dir)?;
    let bundle = bundle(&store, scrubber, run)?;
    let io = |e: std::io::Error| StoreError(format!("bundle: {:?}", e.kind()));
    create_dir(out).map_err(io)?;
    let mut manifest = out.to_path_buf();
    for file in bundle.files {
        if !valid_file_name(&file.name) {
            continue;
        }
        let path = out.join(&file.name);
        open(&path, How::Replace)
            .and_then(|mut f| std::io::Write::write_all(&mut f, &file.data))
            .map_err(io)?;
        if file.name == MANIFEST_FILE {
            manifest = path;
        }
    }
    Ok(manifest)
}

impl Recorder {
    /// Writes the support bundle of THIS run (not the run with the highest id, which may be another process's) into the
    /// new folder `out`; see [`write_run_bundle`]. It is the person's command.
    pub fn write_bundle(&self, out: &Path) -> Result<PathBuf, StoreError> {
        write_run_bundle(&self.dir, out, &self.scrubber, &self.run())
    }
}
