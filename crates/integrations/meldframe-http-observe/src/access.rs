//! The access log: one line for each request, from a middleware around the whole router.
//!
//! The line holds `method`, `route`, `status`, `latency_ms`, `principal` and `request_id`, and nothing else. Each one is
//! chosen so that a client cannot write it: the method is one of the standard names (anything else is `OTHER`), the
//! route is the template the router matched (or `unmatched`), the status and the latency are numbers, the principal is
//! one of three words, and the id is made here. The latency is the time to the response head: a WebSocket upgrade or a
//! stream that stays open is logged when its head is sent, not when it ends.

use crate::metrics::{Metrics, UNMATCHED};
use axum::Router;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderValue, Method};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tracing::Level;

/// The header that carries the request id back to the caller and to a reverse proxy's log. It is made here and never
/// read from the request: a value the caller sent is not trusted into the log.
pub const REQUEST_ID_HEADER: &str = "x-request-id";

/// What kind of credential made the request, when the server knew it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrincipalKind {
    Person,
    Agent,
}

tokio::task_local! {
    /// What the request's credential turned out to be: 0 none, 1 a person, 2 an agent. Set from inside the handler.
    static KIND: Arc<AtomicU8>;
}

/// Tells the request that is being served on this task who its credential was. The server calls it where it resolves a
/// credential, so a request that never reaches that point (a refused path, a public route, a missing credential) stays
/// `anonymous`. Outside a request, or on a task a handler spawned, it does nothing.
pub fn note_principal(kind: PrincipalKind) {
    let _ = KIND.try_with(|slot| {
        slot.store(
            match kind {
                PrincipalKind::Person => 1,
                PrincipalKind::Agent => 2,
            },
            Ordering::Relaxed,
        );
    });
}

fn principal_word(code: u8) -> &'static str {
    match code {
        1 => "person",
        2 => "agent",
        _ => "anonymous",
    }
}

/// A standard method's name, and `OTHER` for any other: the method of a request is the caller's text.
fn method_word(method: &Method) -> &'static str {
    match *method {
        Method::GET => "GET",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::DELETE => "DELETE",
        Method::HEAD => "HEAD",
        Method::OPTIONS => "OPTIONS",
        Method::PATCH => "PATCH",
        _ => "OTHER",
    }
}

/// An id for one request: the second the process started and a counter, in hex (`6578a1c2-1f`). Unique within a run and,
/// with the second, across restarts; it is not a secret and says nothing of the request.
fn request_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static BOOT: OnceLock<u64> = OnceLock::new();
    let boot = *BOOT.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    });
    format!("{boot:x}-{:x}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// `router` with the access log and the request counters around every route and its fallback. Apply it last, after the
/// routes and the site are mounted, so the fallback is covered; a request that no route took is counted under
/// `unmatched`.
pub fn apply(router: Router, metrics: Arc<Metrics>) -> Router {
    router.layer(from_fn_with_state(metrics, record))
}

async fn record(State(metrics): State<Arc<Metrics>>, request: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = method_word(request.method());
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| UNMATCHED.to_owned(), |p| p.as_str().to_owned());
    let id = request_id();
    let slot = Arc::new(AtomicU8::new(0));
    let mut response = KIND.scope(slot.clone(), next.run(request)).await;
    let status = response.status().as_u16();
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let principal = principal_word(slot.load(Ordering::Relaxed));
    metrics.request(&route, status);
    // A server error is the one answer an operator did not expect, so it is a warning and shows at `warn`.
    if status >= 500 {
        tracing::event!(target: "meldframe::access", Level::WARN, method, route = route.as_str(), status, latency_ms, principal, request_id = id.as_str(), "request");
    } else {
        tracing::event!(target: "meldframe::access", Level::INFO, method, route = route.as_str(), status, latency_ms, principal, request_id = id.as_str(), "request");
    }
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }
    response
}
