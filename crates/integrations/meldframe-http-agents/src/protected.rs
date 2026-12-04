//! `/mcp` as an OAuth protected resource (ADR-0022, slice 15b; RFC 9728 and RFC 6750): the metadata document an MCP
//! client reads to learn which authorization server to ask, the two routes that serve it, and the challenge of a 401.
//!
//! Everything here is made once, at start, from three things the host hands in: the public origin (which makes the
//! resource `<origin>/mcp`), the issuer of the authorization server and whether the risk tiers travel as scopes. The
//! document, the address of the document and both challenges are then fixed text: **no request can change them**, so
//! a hostile `Host`, `X-Forwarded-*` or `Forwarded` header cannot point a client at another server. The rules that
//! decide each byte (the shape of an address, the order of the members, the quoting of a header value) are the
//! functions of `meldframe-oidc`; this file only calls them and serves what they wrote.
//!
//! What a client sees:
//!
//! - `GET /.well-known/oauth-protected-resource/mcp` (the path-inserted form of RFC 9728 section 3.1) and
//!   `GET /.well-known/oauth-protected-resource` (the root form): the same compact JSON document, `200`, with
//!   `Content-Type: application/json`, a short public cache life and no cookie, no CORS header. HEAD is answered like
//!   GET without a body; any other method is `405` with `Allow: GET,HEAD`. A route spends the per-address budget of
//!   the server like every other, so a loop on it cannot starve a client's other calls unnoticed.
//! - a `401` of `/mcp` (set by `meldframe-http` through [`Protected::challenger`]): `WWW-Authenticate: Bearer
//!   resource_metadata="<origin>/.well-known/oauth-protected-resource/mcp"`, and, with the tiers as scopes, a `scope`
//!   parameter that asks for `offline_access` and the three tier words. A token that was sent and refused adds
//!   `error="invalid_token"` and a fixed description; a request with no bearer token to judge has no `error`.

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
    routing::get,
};
use meldframe_auth::PublicOrigin;
use meldframe_http::{Challenger, Shared, Unauthenticated, peer};
use meldframe_oidc::{
    Challenge, ChallengeError, METADATA_ROOT_PATH, MetadataError, Resource, ResourceError,
    TierMode, TierSet, metadata_document,
};
use std::sync::Arc;

/// The path of the MCP endpoint, which the resource identifier ends with.
pub const MCP_PATH: &str = "/mcp";

/// How long a client or a proxy may keep the document: it changes only when the operator changes the configuration and
/// restarts, and a short life keeps a changed issuer from being followed for long.
pub const DOCUMENT_MAX_AGE_SECS: u32 = 300;

/// The protected resource of one server: its identifier, the document that describes it and the challenges that
/// point to it.
#[derive(Debug, Clone)]
pub struct Protected {
    resource: Resource,
    mode: TierMode,
    document: Arc<str>,
    missing: HeaderValue,
    invalid: HeaderValue,
}

/// Why a protected resource could not be made. The words repeat nothing of what the operator wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedError {
    /// `<public origin>/mcp` is not a resource identifier (for example an `https` origin whose host has one label).
    Resource(ResourceError),
    /// The issuer is not a plain `https` (or loopback `http`) address.
    Metadata(MetadataError),
    /// A challenge could not be written (not reachable from a resource and the fixed words).
    Challenge(ChallengeError),
}

impl std::fmt::Display for ProtectedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProtectedError::Resource(e) => write!(f, "the resource of /mcp is not valid: {e}"),
            ProtectedError::Metadata(e) => write!(f, "the metadata document is not valid: {e}"),
            ProtectedError::Challenge(e) => write!(f, "the challenge is not valid: {e}"),
        }
    }
}

impl std::error::Error for ProtectedError {}

impl Protected {
    /// The protected resource at `<origin>/mcp` whose tokens are issued by `issuer`. With [`TierMode::Required`] the
    /// metadata and the challenges advertise the three tier words; with [`TierMode::Off`] they advertise only
    /// `offline_access` and no `scope` is ever written to a challenge.
    pub fn new(
        origin: &PublicOrigin,
        issuer: &str,
        mode: TierMode,
    ) -> Result<Protected, ProtectedError> {
        let resource = Resource::new(&format!("{}{MCP_PATH}", origin.as_str()))
            .map_err(ProtectedError::Resource)?;
        let document =
            metadata_document(&resource, issuer, mode).map_err(ProtectedError::Metadata)?;
        // A client that follows the challenge asks for every tier: the person decides how far the grant reaches.
        let ask = TierSet::all();
        let header = |challenge: Challenge| {
            let text = challenge
                .header(&resource, mode)
                .map_err(ProtectedError::Challenge)?;
            HeaderValue::from_str(&text)
                .map_err(|_| ProtectedError::Challenge(ChallengeError::Unquotable))
        };
        Ok(Protected {
            missing: header(Challenge::Missing { scope: ask })?,
            invalid: header(Challenge::InvalidToken { scope: ask })?,
            document: document.into(),
            resource,
            mode,
        })
    }

    /// The identifier of the resource, which an access token must name in its `aud` claim (`<origin>/mcp`).
    pub fn resource(&self) -> &Resource {
        &self.resource
    }

    /// Whether the tiers travel as scopes.
    pub fn mode(&self) -> TierMode {
        self.mode
    }

    /// The address of the metadata document, which every challenge names.
    pub fn metadata_url(&self) -> String {
        self.resource.metadata_url()
    }

    /// The document, exactly as it is served.
    pub fn document(&self) -> &str {
        &self.document
    }

    /// The `WWW-Authenticate` value of a 401 for `why`.
    pub fn challenge(&self, why: Unauthenticated) -> &HeaderValue {
        match why {
            Unauthenticated::Missing => &self.missing,
            Unauthenticated::Invalid => &self.invalid,
        }
    }

    /// The closure `meldframe-http` puts on the 401 of `/mcp` (`McpConfig::challenge`).
    pub fn challenger(&self) -> Challenger {
        let this = self.clone();
        Challenger::new(move |why| Some(this.challenge(why).clone()))
    }

    /// The challenge of a token that is good and reaches too little, for a caller that has the tiers the token holds
    /// and the one the call needs (`tiers`: both together, so the new token loses nothing). It is an error with the
    /// tiers off (no tier word is advertised, so there is nothing to ask for) and for an empty set. Nothing calls it
    /// yet: a tool refusal travels inside a `200` of MCP, and the resolver of 15c decides where a status can carry it.
    pub fn insufficient_scope(&self, tiers: TierSet) -> Result<HeaderValue, ProtectedError> {
        let text = Challenge::InsufficientScope { needed: tiers }
            .header(&self.resource, self.mode)
            .map_err(ProtectedError::Challenge)?;
        HeaderValue::from_str(&text)
            .map_err(|_| ProtectedError::Challenge(ChallengeError::Unquotable))
    }

    /// The two routes of the document, to merge into the router of `shared`: the path-inserted form and the root form
    /// (they are different addresses, because the resource has a path).
    pub fn routes(&self, shared: Arc<Shared>) -> Router {
        let served = Served {
            shared,
            document: self.document.clone(),
        };
        Router::new()
            .route(&self.resource.metadata_path(), get(document))
            .route(METADATA_ROOT_PATH, get(document))
            .with_state(served)
    }
}

#[derive(Clone)]
struct Served {
    shared: Arc<Shared>,
    document: Arc<str>,
}

async fn document(State(s): State<Served>, req: Request) -> Response {
    // The per-address budget first, as every route of the server: the document is public, but it is not free.
    if let Err(refused) = s.shared.client_ok(&peer(&req)) {
        return refused.into_response();
    }
    let cache = format!("public, max-age={DOCUMENT_MAX_AGE_SECS}");
    (
        [
            (header::CONTENT_TYPE, "application/json".to_owned()),
            (header::CACHE_CONTROL, cache),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        ],
        s.document.to_string(),
    )
        .into_response()
}
