//! Opening the files of a run: the owner only, and never through a link.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

/// How a file is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    /// Create or empty it, and write.
    Replace,
    /// Create it if it is not there, and add to the end.
    Append,
    /// Read it.
    Read,
}

/// Opens `path` with `how`. On Unix the file is created with mode 0600 and opened with `O_NOFOLLOW` (a link as the last
/// part of the path is refused by the system, with no gap between a check and the open) and `O_NONBLOCK` (a FIFO planted
/// under a name of the store does not make the open wait); the opened file must then be a regular file, checked on the
/// file itself. Elsewhere a link is looked for just before the open, which leaves a gap, and the permissions are the
/// system's. A link in the folder above the file is not looked at here: [`crate::fs::FsStore`] checks its run folder.
pub(crate) fn open(path: &Path, how: How) -> io::Result<File> {
    let mut options = OpenOptions::new();
    match how {
        How::Replace => options.write(true).create(true).truncate(true),
        How::Append => options.append(true).create(true),
        How::Read => options.read(true),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a link"));
    }
    let file = options.open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ))
    }
}

/// Makes the folder `path` (not its parents) with mode 0700 on Unix.
pub(crate) fn create_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Makes the folder `path` and its parents, each new one with mode 0700 on Unix; one that exists is left as it is.
pub(crate) fn create_dir_all(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}
