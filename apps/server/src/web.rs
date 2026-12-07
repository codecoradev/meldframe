//! The editor on the server's own origin (ADR-0022, slice 13c): `MELDFRAME_WEB_DIR` names the build (`apps/web/dist`),
//! [`open`] checks it at start and [`mount`] makes the site what no route took.
//!
//! The cookie of a person is `__Host-` and the `Origin` check is exact, so the page and the API share one origin: the
//! site answers what the API does not. Three rules keep the two apart.
//!
//! - **The API keeps its own paths.** A request that no route took and that is under the API's names (`/v1`, `/mcp`,
//!   `/captures`, `/.well-known`) goes to the fallback the router had before the site was mounted, so it is refused as it
//!   always was (the gate says 401 with no credential, a 404 or a 405 with one). A file of the build can never answer
//!   there, whatever it is called. Every other path is a file of the build or the 404 of the site.
//! - **The page headers are the site's.** The policy is the page's: the API's answers are JSON that a browser does not
//!   render, they set their own `Cache-Control` and type, and a second `Content-Security-Policy` on them would be
//!   intersected with the first, so the server stamps the four headers on the site's answers only (`Site::router` does it
//!   once, on every answer, 404 and 405 included).
//! - **HSTS follows the public origin.** `Strict-Transport-Security` is sent when `MELDFRAME_PUBLIC_ORIGIN` is `https`,
//!   which is also the case behind a proxy that ends TLS (the server itself speaks http there, and the browser sees the
//!   header over the proxy's https). With no origin, or an `http` one (development on loopback), it is not sent.

use axum::Router;
use axum::extract::{Request, State};
use axum::handler::Handler;
use axum::response::Response;
use meldframe_http_web::{Headers, Site};
use std::ffi::OsString;
use std::path::Path;
use tower::ServiceExt;

/// The variable that names the build directory.
pub(crate) const VAR: &str = "MELDFRAME_WEB_DIR";

/// The names the API owns. A path under one that no route took is the API's to refuse, never a file's to answer.
const API: [&str; 4] = ["/v1", "/mcp", "/captures", "/.well-known"];

/// The site of `set` (the value of [`VAR`]; `None` when it is unset, which means the server serves no pages). `https` is
/// whether the public origin is `https`. A value that is empty, not text, not an absolute path, or not a directory with
/// a regular `index.html` in it is an error that names the variable: a build that is missing is a mistake to find at
/// start, not a 404 on the first visit.
pub(crate) fn open(set: Option<OsString>, https: bool) -> Result<Option<Site>, String> {
    let Some(set) = set else {
        return Ok(None);
    };
    let Some(text) = set.to_str() else {
        return Err(format!("{VAR} is not text"));
    };
    let text = text.trim();
    if text.is_empty() {
        return Err(format!(
            "{VAR} is set but empty; unset it to serve no pages"
        ));
    }
    if !Path::new(text).is_absolute() {
        return Err(format!(
            "{VAR}: {text:?} is not an absolute path (a relative one would depend on where the server was started)"
        ));
    }
    Site::open(text, Headers::new(https))
        .map(Some)
        .map_err(|e| format!("{VAR} {text}: {e}"))
}

/// Whether the API owns `path`: a name of [`API`], alone or with a path under it.
fn is_api(path: &str) -> bool {
    API.iter().any(|name| {
        path.strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// `app` with the site behind it: a request that no route took goes to the site, unless it is under a name of the API,
/// where `app` as it was (its own fallback, the gate of `/mcp`) answers.
pub(crate) fn mount(app: Router, site: &Site) -> Router {
    let both = Split {
        // The router as it is now: its fallback is the one the API had, and it has no site, so this cannot loop.
        api: app.clone(),
        site: site.router(),
    };
    app.fallback_service(split.with_state(both))
}

/// The two routers a request that no route took can go to.
#[derive(Clone)]
struct Split {
    api: Router,
    site: Router,
}

async fn split(State(both): State<Split>, request: Request) -> Response {
    let to = if is_api(request.uri().path()) {
        both.api
    } else {
        both.site
    };
    to.oneshot(request)
        .await
        .unwrap_or_else(|never| match never {})
}
