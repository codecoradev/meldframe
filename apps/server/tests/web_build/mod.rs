//! A built editor on disk for the tests that mount it (ADR-0022, slice 13c): a temporary directory laid out as Vite
//! writes `apps/web/dist`, and a secret beside it that must never be served. The directory goes when the value drops.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub const INDEX: &str = "<!doctype html><html><head><title>Meldframe</title></head><body><div id=\"app\"></div></body></html>\n";
pub const SECRET: &str = "TOP-SECRET-OUTSIDE-THE-BUILD";

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub struct Build {
    pub base: PathBuf,
    pub dist: PathBuf,
}

impl Build {
    /// A build with an `index.html`, one hashed asset, and names that the API owns (`v1/health`, `mcp`), so a test can
    /// show that a file never shadows a route.
    pub fn new() -> Self {
        let build = Self::empty();
        build.write("index.html", INDEX);
        build.write("assets/index-AbCd1234.js", "export const a = 1;\n");
        build.write("v1/health", "FILE-NOT-THE-API");
        build.write("mcp", "FILE-NOT-THE-API");
        build.write("v1/session", "FILE-NOT-THE-API");
        build
    }

    /// A directory with nothing in it: not a build.
    pub fn empty() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let base =
            std::env::temp_dir().join(format!("mfserver-web-{}-{n}-{stamp}", std::process::id()));
        let dist = base.join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(base.join("secret.txt"), SECRET).unwrap();
        Self { base, dist }
    }

    pub fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) {
        let path = self.dist.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// The directory as the variable carries it: an absolute path.
    pub fn dir(&self) -> &str {
        self.dist.to_str().unwrap()
    }

    pub fn path(&self) -> &Path {
        &self.dist
    }
}

impl Drop for Build {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}
