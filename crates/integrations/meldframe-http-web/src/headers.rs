//! The response headers of the editor's origin, set once on every response.

use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::{
    CONTENT_SECURITY_POLICY, HeaderMap, HeaderName, HeaderValue, REFERRER_POLICY,
    STRICT_TRANSPORT_SECURITY,
};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;

/// The policy of the editor, checked against the real build in a real browser (`packages/web-e2e/scripts/csp-e2e.mjs`).
/// What each part allows and why is in ADR-0022, slice 13b.
pub const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

const NOSNIFF: HeaderName = HeaderName::from_static("x-content-type-options");

/// One year, with no `includeSubDomains` and no `preload`: this origin can say it of itself and cannot say it of its
/// siblings, and a preload list is a public act that the owner orders.
const HSTS: &str = "max-age=31536000";

/// The security headers of a response, made once from the deployment (`https` or not, which policy).
#[derive(Clone, Debug)]
pub struct Headers {
    csp: HeaderValue,
    https: bool,
}

impl Headers {
    /// The headers of the editor with the policy of [`CSP`]. `https` is true when the public origin is `https`: only then
    /// does a response carry `Strict-Transport-Security` (a browser ignores it on http, and a development server on a
    /// loopback address must not teach a browser to refuse http for `localhost`).
    pub fn new(https: bool) -> Self {
        Self {
            csp: HeaderValue::from_static(CSP),
            https,
        }
    }

    /// The same headers with another policy: a deployment that needs a relaxation, and the browser check's negative case.
    /// A text that is not a header value (a control character, a line break) is refused.
    pub fn with_csp(mut self, csp: &str) -> Result<Self, String> {
        self.csp = HeaderValue::from_str(csp)
            .map_err(|_| "the policy is not a valid header value".to_string())?;
        if csp.trim().is_empty() {
            return Err("the policy is empty".into());
        }
        Ok(self)
    }

    /// Sets the headers on `map`, replacing any value a handler put there: the policy is the server's, not the handler's.
    pub fn stamp(&self, map: &mut HeaderMap) {
        map.insert(CONTENT_SECURITY_POLICY, self.csp.clone());
        map.insert(NOSNIFF, HeaderValue::from_static("nosniff"));
        map.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        if self.https {
            map.insert(STRICT_TRANSPORT_SECURITY, HeaderValue::from_static(HSTS));
        }
    }
}

async fn stamp(State(headers): State<Headers>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    headers.stamp(response.headers_mut());
    response
}

/// Wraps `router` so that every response it makes, whatever route made it, carries `headers`. The editor's own router is
/// already wrapped; the server wraps the whole app with the same call if it wants the policy on the API's answers too.
pub fn layer<S>(router: Router<S>, headers: Headers) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.layer(from_fn_with_state(headers, stamp))
}
