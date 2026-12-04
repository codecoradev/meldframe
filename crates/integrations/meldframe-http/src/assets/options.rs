//! What the server decides around the asset routes.

use crate::Check;
use meldframe_module::RiskTier;
use std::sync::Arc;
use std::time::Duration;

/// What the server decides around the routes.
#[derive(Clone)]
pub struct Options {
    /// Uploads being read at once, in all.
    pub uploads: usize,
    /// The same, per principal.
    pub uploads_per_principal: usize,
    /// The longest an upload may take to arrive: an image of 10 MiB needs far longer than a JSON call.
    pub upload_timeout: Duration,
    /// The check of a write: `POST /v1/assets` and the `upload_asset` tool both ask it with the caller's principal, and
    /// only `Policy::Auto` lets an upload run (a Change). The server builds it from the registry's policy for the tool,
    /// so a caller whose cap lacks the Change tier is refused as `forbidden`. The reads (`GET /v1/assets` and
    /// `GET /v1/assets/{id}`) ask nothing: a Read is allowed for every credential. The default is the default policy of
    /// a Change, read through the principal.
    pub policy: Check,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("uploads", &self.uploads)
            .field("uploads_per_principal", &self.uploads_per_principal)
            .field("upload_timeout", &self.upload_timeout)
            .finish_non_exhaustive()
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            uploads: 8,
            uploads_per_principal: 2,
            upload_timeout: Duration::from_secs(60),
            policy: crate::standard(RiskTier::Change),
        }
    }
}

/// What a workspace has written besides its assets and the storage limit it is held to: `(bytes of ops, limit)`.
/// The server answers it from its gate.
pub type OpsStorage = Arc<dyn Fn(&str) -> (u64, Option<u64>) + Send + Sync>;
