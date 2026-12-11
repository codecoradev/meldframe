//! CORS for a browser-based MCP client, off unless the operator lists origins (`MELDFRAME_MCP_CORS_ORIGINS`).
//!
//! The credential of `/mcp` is a bearer header and never a cookie, so a listed origin gains nothing beyond what holding
//! the token gives, and `Access-Control-Allow-Credentials` is never sent. The layer touches only `/mcp` and the
//! protected-resource metadata (`/.well-known/oauth-protected-resource`), and only for an `Origin` that equals a listed
//! one to the byte: the origin is echoed (never `*`) and `WWW-Authenticate` and `Mcp-Session-Id` are exposed so a page
//! can read the challenge that starts discovery. A preflight from a listed origin is answered `204` before the credential
//! gate (a preflight carries none); one from any other origin goes on as it did before and gets no CORS header. A
//! request with no `Origin` (a server-side client, as a connector's backend is) gets no CORS header either.
//!
//! `Vary: Origin` is on every answer for a covered path once origins are listed, whatever the `Origin` was (listed,
//! unlisted or absent), because the answer depends on it and the protected-resource documents are `Cache-Control:
//! public, max-age=300`: a shared cache that kept the answer made for one origin must not serve it to another.

use axum::{
    Router,
    extract::Request,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

/// At most this many origins may be listed.
const MAX_ORIGINS: usize = 16;
const METHODS: &str = "POST, GET, DELETE, OPTIONS";
/// The request headers a client of either revision of MCP sends (`Mcp-Method` and `Mcp-Name` are the mirrored headers of
/// 2026-07-28).
const HEADERS: &str = "authorization, content-type, accept, mcp-protocol-version, mcp-session-id, last-event-id, mcp-method, mcp-name";
const EXPOSED: &str = "www-authenticate, mcp-session-id";
const MAX_AGE: &str = "86400";

/// The origins that may call `/mcp` from a browser.
#[derive(Debug, Clone)]
pub struct McpCors {
    origins: Arc<Vec<String>>,
}

impl McpCors {
    /// The comma separated list of the operator: `Ok(None)` for an empty one, an error that names the entry for any that
    /// is not an exact origin. An origin is `https://` and a lower-case DNS name of two labels or more (an optional port
    /// of 1 to 65535), or `http://` and `localhost` or `127.0.0.1` (the inspector on a developer machine); a wildcard, a
    /// path, a user name, an IP address other than loopback, a name with capitals and the scheme's own port (`:443` for
    /// `https`, `:80` for `http`, which a browser leaves out of an origin, so the entry could never match) are refused.
    pub fn parse(list: &str) -> Result<Option<McpCors>, String> {
        let mut origins = Vec::new();
        for entry in list.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            if !origin_ok(entry) {
                return Err(format!(
                    "{entry:?} is not an exact origin (https://name or http://localhost, no path, no wildcard, and no default port: a browser leaves :443 and :80 out of an origin)"
                ));
            }
            if !origins.iter().any(|o| o == entry) {
                origins.push(entry.to_owned());
            }
        }
        if origins.len() > MAX_ORIGINS {
            return Err(format!("more than {MAX_ORIGINS} origins"));
        }
        Ok((!origins.is_empty()).then(|| McpCors {
            origins: Arc::new(origins),
        }))
    }

    /// `router` with the layer in front of everything it has, so a preflight is answered before any gate.
    pub fn layer(self, router: Router) -> Router {
        router.layer(middleware::from_fn(move |req: Request, next: Next| {
            let cors = self.clone();
            async move { cors.handle(req, next).await }
        }))
    }

    async fn handle(self, req: Request, next: Next) -> Response {
        if !covered(req.uri().path()) {
            return next.run(req).await;
        }
        let mut reply = self.cors(req, next).await;
        vary_on_origin(reply.headers_mut());
        reply
    }

    async fn cors(self, req: Request, next: Next) -> Response {
        let Some(origin) = listed(req.headers(), &self.origins) else {
            return next.run(req).await;
        };
        let preflight = req.method() == Method::OPTIONS
            && req.headers().contains_key("access-control-request-method");
        if preflight {
            let mut reply = StatusCode::NO_CONTENT.into_response();
            let h = reply.headers_mut();
            h.insert(
                "access-control-allow-methods",
                HeaderValue::from_static(METHODS),
            );
            h.insert(
                "access-control-allow-headers",
                HeaderValue::from_static(HEADERS),
            );
            h.insert("access-control-max-age", HeaderValue::from_static(MAX_AGE));
            h.insert("access-control-allow-origin", origin);
            return reply;
        }
        let mut reply = next.run(req).await;
        let h = reply.headers_mut();
        h.insert(
            "access-control-expose-headers",
            HeaderValue::from_static(EXPOSED),
        );
        h.insert("access-control-allow-origin", origin);
        reply
    }
}

/// The two paths this layer is for.
fn covered(path: &str) -> bool {
    path == "/mcp"
        || path.starts_with("/mcp/")
        || path == "/.well-known/oauth-protected-resource"
        || path.starts_with("/.well-known/oauth-protected-resource/")
}

/// The one `Origin` header, when it is a listed origin.
fn listed(headers: &HeaderMap, origins: &[String]) -> Option<HeaderValue> {
    let mut all = headers.get_all(header::ORIGIN).iter();
    let (Some(value), None) = (all.next(), all.next()) else {
        return None;
    };
    let text = value.to_str().ok()?;
    origins.iter().any(|o| o == text).then(|| value.clone())
}

/// `Vary: Origin`, once: not added when the answer already says it (or `*`, which covers it).
fn vary_on_origin(h: &mut HeaderMap) {
    let said = h
        .get_all(header::VARY)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "origin" | "*"));
    if !said {
        h.append(header::VARY, HeaderValue::from_static("origin"));
    }
}

/// An exact origin, as `parse` describes it.
fn origin_ok(entry: &str) -> bool {
    let (https, rest) = match entry.strip_prefix("https://") {
        Some(rest) => (true, rest),
        None => match entry.strip_prefix("http://") {
            Some(rest) => (false, rest),
            None => return false,
        },
    };
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    // A browser leaves the scheme's own port out of an origin, so an entry that writes it would never match.
    let own = if https { 443 } else { 80 };
    let port_ok = port.is_none_or(|p| meldframe_text::port_number(p, Some(own)));
    let host_ok = if https {
        meldframe_text::dns_name(host, 2)
    } else {
        host == "localhost" || host == "127.0.0.1"
    };
    port_ok && host_ok
}
