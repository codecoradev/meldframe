//! What a protected resource says with its 401 (ADR-0022, slice 15b): the seam through which a host puts the
//! `WWW-Authenticate` challenge of RFC 6750 and RFC 9728 on the answer of a route.
//!
//! This crate writes no challenge of its own beyond the bare `Bearer` it always sent. A host that serves `/mcp` as an
//! OAuth protected resource hands the route a [`Challenger`], a closure that says, for each reason a call has no
//! principal ([`Unauthenticated`]), the whole header value; the closure is built where the address of the metadata
//! document is known (`meldframe-http-agents`), so no address is ever read from a request here. The answer's code,
//! status and body are never touched: a challenge changes the header and nothing else.

use axum::http::HeaderValue;
use std::sync::Arc;

/// Why a call has no principal: the two kinds of 401 that RFC 6750 section 3.1 tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unauthenticated {
    /// There is no bearer credential to judge: no `Authorization` header (a cookie alone is no credential on `/mcp`),
    /// or a header that is not exactly one `Bearer` token with text in it (another scheme, a repeated header, an empty
    /// token). The challenge carries no `error`.
    Missing,
    /// A bearer token was sent and the authenticator refused it. The challenge says `invalid_token`.
    Invalid,
}

/// Says the `WWW-Authenticate` value of a 401. `None` keeps the bare `Bearer`.
#[derive(Clone)]
#[cfg_attr(
    not(feature = "mcp"),
    allow(dead_code, reason = "only the MCP route puts a challenge on a 401")
)]
pub struct Challenger(Arc<dyn Fn(Unauthenticated) -> Option<HeaderValue> + Send + Sync>);

impl Challenger {
    /// A challenger from `say`, which is asked once for every 401 of the route.
    pub fn new(
        say: impl Fn(Unauthenticated) -> Option<HeaderValue> + Send + Sync + 'static,
    ) -> Self {
        Challenger(Arc::new(say))
    }

    #[cfg_attr(
        not(feature = "mcp"),
        allow(dead_code, reason = "only the MCP route puts a challenge on a 401")
    )]
    pub(crate) fn header(&self, why: Unauthenticated) -> Option<HeaderValue> {
        (self.0)(why)
    }
}

impl std::fmt::Debug for Challenger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Challenger").finish_non_exhaustive()
    }
}
