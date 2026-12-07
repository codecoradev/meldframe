//! The capture relay's limits: images of at most `CAPTURE_MAX_BYTES` (4 MiB, about 5.5 MiB as base64) and
//! `EXPORT_MAX_PIXELS` (16 million pixels), 20 seconds for the editor to answer. The two image limits are the app layer's
//! constants (`meldframe-app-export-model`), read here and not written again, so an export and a capture of one node agree.
#![cfg(feature = "capture")]

use meldframe_app_export_model::raster::{CAPTURE_MAX_BYTES, EXPORT_MAX_PIXELS};

pub(crate) const CAPTURE: capture::Config = capture::Config {
    max_bytes: CAPTURE_MAX_BYTES as usize,
    max_pixels: EXPORT_MAX_PIXELS,
    timeout_ms: 20_000,
    max_pending: 64,
    max_pending_per_client: 4,
    max_clients: 256,
    max_pending_per_workspace: 16,
    max_pending_per_principal: 4,
    max_clients_per_workspace: 32,
};

#[cfg(test)]
mod tests {
    use super::{CAPTURE, CAPTURE_MAX_BYTES, EXPORT_MAX_PIXELS};

    /// The relay and the app layer share one pair of limits: a capture is refused at the same area and the same size as an
    /// export, because both read the same constants (`CAPTURE` holds no number of its own for them). The test fails if a
    /// literal comes back and the two drift.
    #[test]
    fn capture_limits_are_the_app_layers() {
        assert_eq!(CAPTURE.max_pixels, EXPORT_MAX_PIXELS);
        assert_eq!(CAPTURE.max_bytes as u64, CAPTURE_MAX_BYTES);
    }
}
