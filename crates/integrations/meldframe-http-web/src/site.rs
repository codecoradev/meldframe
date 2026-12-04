//! The directory of the build, checked once when the server starts.

use crate::headers::Headers;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Why a directory cannot be served. The server stops at start with this text: a missing build is a deployment mistake to
/// find then, not a 404 on the first visit.
#[derive(Debug)]
pub enum OpenError {
    /// The path does not exist or cannot be read.
    Unreadable(String),
    /// The path is not a directory.
    NotADirectory,
    /// The directory has no `index.html` (a regular file inside it): `npm run build` in `apps/web` was not run.
    NoIndex,
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(why) => write!(f, "the web directory cannot be read: {why}"),
            Self::NotADirectory => f.write_str("the web directory is not a directory"),
            Self::NoIndex => f.write_str(
                "the web directory has no index.html (build the editor first: `npm run build` in apps/web)",
            ),
        }
    }
}

impl std::error::Error for OpenError {}

/// A directory of static files and the headers every answer from it carries. A clone shares them.
#[derive(Clone, Debug)]
pub struct Site {
    pub(crate) inner: Arc<Inner>,
}

#[derive(Debug)]
pub(crate) struct Inner {
    /// The directory with every symlink resolved: a file is served only if its own resolved path is inside it.
    pub root: PathBuf,
    pub headers: Headers,
}

impl Site {
    /// Opens `dir`, which must be a directory with an `index.html` in it. The path is resolved once (a symlink to the
    /// build directory is fine; a symlink inside it that leads out is not served).
    pub fn open(dir: impl AsRef<Path>, headers: Headers) -> Result<Self, OpenError> {
        let root = std::fs::canonicalize(dir.as_ref())
            .map_err(|e| OpenError::Unreadable(e.kind().to_string()))?;
        if !root.is_dir() {
            return Err(OpenError::NotADirectory);
        }
        let index =
            std::fs::canonicalize(root.join("index.html")).map_err(|_| OpenError::NoIndex)?;
        if !index.starts_with(&root) || !index.is_file() {
            return Err(OpenError::NoIndex);
        }
        Ok(Self {
            inner: Arc::new(Inner { root, headers }),
        })
    }

    /// The resolved directory.
    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    /// The headers of every answer.
    pub fn headers(&self) -> &Headers {
        &self.inner.headers
    }
}
