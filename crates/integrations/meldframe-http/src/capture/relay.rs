//! The relay of one server: [`Capture`] and the [`Options`] the server decides around it.

use super::hook;
use super::hub::Hub;
use super::tool;
use super::upload;
use crate::live::{ClientHook, LiveSource};
use crate::mcp::{Extra, Reader};
use crate::{Clock, Shared};
use axum::Router;
use std::sync::Arc;

/// What the server decides around the relay.
#[derive(Clone)]
pub struct Options {
    /// Uploads being read at once, in all.
    pub uploads: usize,
    /// The same, per principal.
    pub uploads_per_principal: usize,
    /// The check of the `capture` tool, asked with the caller's principal on every call: only `Policy::Auto` lets a
    /// call run. The server builds it from the registry's policy for the tool (a Read), so a caller whose cap lacks the
    /// Read tier is refused with `forbidden`, as are Ask, Deny and a policy that cannot be read. The upload route and
    /// the hook of the live socket are Reads that every credential may use and ask nothing.
    pub policy: crate::Check,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("uploads", &self.uploads)
            .field("uploads_per_principal", &self.uploads_per_principal)
            .finish_non_exhaustive()
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            uploads: 8,
            uploads_per_principal: 2,
            policy: crate::standard(meldframe_module::RiskTier::Read),
        }
    }
}

/// The capture relay of one server.
#[derive(Debug, Clone)]
pub struct Capture {
    hub: Arc<Hub>,
}

impl Capture {
    /// `source` publishes the request to an editor's stream and `reader` tells the file's sequence number.
    /// `clock` is the adapter's clock, the one the live timer uses.
    pub fn new(
        shared: Arc<Shared>,
        source: Arc<dyn LiveSource>,
        reader: Arc<dyn Reader>,
        clock: Clock,
        config: capture::Config,
        options: Options,
    ) -> Capture {
        Capture {
            hub: Arc::new(Hub::new(shared, source, reader, clock, config, options)),
        }
    }

    /// The hook for `LiveConfig::hook`.
    pub fn hook(&self) -> Arc<dyn ClientHook> {
        Arc::new(hook::Hook(self.hub.clone()))
    }

    /// The tool for `McpConfig::extra`.
    pub fn tool(&self) -> Arc<dyn Extra> {
        Arc::new(tool::CaptureTool(self.hub.clone()))
    }

    /// `POST /captures/{requestId}`, to merge into the router.
    pub fn routes(&self) -> Router {
        upload::routes(self.hub.clone())
    }
}
