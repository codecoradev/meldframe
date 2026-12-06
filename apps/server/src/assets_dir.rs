//! The directory of the uploaded images, opened at start.
#![cfg(feature = "assets")]

use meldframe_server::Server;
use std::sync::Arc;

/// The store of the assets and the count of their bytes.
pub(crate) struct Disk {
    pub(crate) blobs: Arc<dyn assets::BlobStore>,
    pub(crate) usage: assets::Usage,
}

impl Disk {
    /// The store of the assets in its directory (checked now, so a bad one is an error at start and not a 503 on the
    /// first upload).
    pub(crate) fn open(release: bool) -> Result<Disk, Box<dyn std::error::Error>> {
        let dir = meldframe_http::assets::assets_dir(
            release,
            std::env::var("MELDFRAME_ASSETS_DIR").ok().as_deref(),
        )?;
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::metadata(&dir))
            .and_then(|m| match m.permissions().readonly() {
                true => Err(std::io::Error::other("the directory is read-only")),
                false => Ok(()),
            })
            .map_err(|e| format!("MELDFRAME_ASSETS_DIR {dir}: {e}"))?;
        println!("assets in {dir}");
        let blobs: Arc<dyn assets::BlobStore> = Arc::new(assets::DiskBlobs::new(dir));
        let usage = assets::Usage::new(blobs.clone());
        Ok(Disk { blobs, usage })
    }

    /// The assets count against the storage limit of their workspace, in the gate and in the upload route.
    pub(crate) fn charge(&self, server: Server) -> Server {
        let held = self.usage.clone();
        server.with_extra_storage(move |ws| held.used(ws).unwrap_or(0))
    }
}
