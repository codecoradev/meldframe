//! The `/mcp` route: the settings it takes, the authentication in front of it and the service behind it.

use super::{Extra, Handler, Reader};
use crate::{Challenger, Reply, rest, shared::Shared};
use axum::{
    Router,
    extract::{Request, State},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use std::sync::Arc;

/// Settings of the MCP route.
#[derive(Debug, Clone, Default)]
pub struct McpConfig {
    /// Tools of other crates to serve besides [`super::TOOLS`] (capture, upload_asset, make_variant).
    pub extra: Vec<Arc<dyn Extra>>,
    /// Host names the route answers to besides the loopback names (`localhost`, `127.0.0.1`, `::1`), which it
    /// always answers to: the guard against DNS rebinding. A public deployment lists its own names.
    /// `Origin` is not validated: the route has no cookies and no CORS, a call needs the Bearer token.
    pub allowed_hosts: Vec<String>,
    /// The `WWW-Authenticate` challenge of a 401 of this route (ADR-0022, slice 15b): `/mcp` is an OAuth protected
    /// resource, and a call with no usable credential is told where its metadata is. `None` keeps the bare `Bearer`.
    pub challenge: Option<Challenger>,
    /// Refuse a credential of a person with `403 agent_required` (ADR-0022, slice 15c): `/mcp` is for an agent's token,
    /// whose grant the person approves, and a person who reaches it with a bearer credential (a development token
    /// that is listed in `MELDFRAME_REVIEWERS` is the one way today) is not an agent. The kind is the credential's,
    /// never the request's. Off by default, so the development setup in which an agent shares the editor's token
    /// keeps working; the server turns it on when `/mcp` is a protected resource.
    pub agents_only: bool,
}

/// What the gate in front of the route holds: the shared state and the challenge of a 401.
#[derive(Clone)]
struct Front {
    shared: Arc<Shared>,
    challenge: Option<Challenger>,
    agents_only: bool,
}

/// Authenticate before MCP sees the request, with the same checks and budgets as REST: the client's rate, the
/// token, the principal's rate. The principal goes into the request for the tool call. A 401 gets the challenge of
/// the route, if it has one; every other refusal is as REST gives it.
///
/// The layer also wraps the fallback of this router, which `merge` makes the fallback of the whole server, so a path
/// no route has comes here too and is refused as it always was (401 with no credential). Only a path of `/mcp` is
/// told where the metadata of the resource is: the challenge names the resource of `/mcp`, and a client that is
/// refused on another path has not asked for it.
async fn gate(State(front): State<Front>, mut req: Request, next: Next) -> Response {
    let mcp = {
        let path = req.uri().path();
        path == "/mcp" || path.starts_with("/mcp/")
    };
    match front.shared.caller(&rest::peer(&req), req.headers()).await {
        Ok(who) if front.agents_only && who.as_person().is_some() => {
            Reply::agent_required().into_response()
        }
        Ok(who) => {
            req.extensions_mut().insert(who);
            next.run(req).await
        }
        Err(reply) => match &front.challenge {
            Some(c) if mcp => reply.challenged(c).into_response(),
            _ => reply.into_response(),
        },
    }
}

/// The `/mcp` route over `shared`, to merge into the router of the same `shared`.
pub fn routes(shared: Arc<Shared>, reader: Arc<dyn Reader>, cfg: McpConfig) -> Router {
    let mut config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(shared.max_body);
    let loopback = ["localhost", "127.0.0.1", "::1"].map(String::from);
    config = config.with_allowed_hosts(loopback.into_iter().chain(cfg.allowed_hosts));
    let handler = Handler {
        shared: shared.clone(),
        reader,
        extra: cfg.extra,
    };
    let front = Front {
        shared,
        challenge: cfg.challenge,
        agents_only: cfg.agents_only,
    };
    let service: StreamableHttpService<Handler, LocalSessionManager> =
        StreamableHttpService::new(move || Ok(handler.clone()), Default::default(), config);
    Router::new()
        .nest_service("/mcp", service)
        .layer(middleware::from_fn_with_state(front, gate))
}
