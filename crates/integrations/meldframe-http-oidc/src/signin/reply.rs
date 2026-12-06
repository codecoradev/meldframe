//! What the sign-in routes answer: a redirect with its headers, or the JSON error of the rest of the server.
//!
//! A person's browser is navigated to the login and callback routes, so a failure of a sign-in is a redirect to
//! `/?login_error=<code>` with one of eight stable codes and no detail (ADR-0022). A refusal that is not about the
//! sign-in itself (a wrong origin, a rate limit) is the JSON error of the other routes, `{"error": {"code", "message",
//! "retryable"}}`, with the same codes (`docs/error-codes.md`). Every answer says `Cache-Control: no-store`, and
//! a redirect `Referrer-Policy: no-referrer`, so that nothing of a login is kept or leaked by a cache or a `Referer`.

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use serde_json::json;
use std::time::Duration;

/// The eight codes of `login_error` (ADR-0022). A closed set: the page and the tests know no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginError {
    /// The person said no at the provider.
    Cancelled,
    /// The attempt is gone or too old: the cookie, the record or the time.
    Expired,
    /// The `state` of the response is not the one that was sent.
    State,
    /// The response names another issuer, or none where one is required.
    Issuer,
    /// The code could not be exchanged.
    Exchange,
    /// The ID token broke a rule.
    Token,
    /// The person is not admitted: sign-up is closed, the people are at their cap, or the person is disabled.
    SignupClosed,
    /// The provider or the store could not answer.
    Unavailable,
}

impl LoginError {
    /// Every code, in the order the ADR lists them.
    pub const ALL: [LoginError; 8] = [
        LoginError::Cancelled,
        LoginError::Expired,
        LoginError::State,
        LoginError::Issuer,
        LoginError::Exchange,
        LoginError::Token,
        LoginError::SignupClosed,
        LoginError::Unavailable,
    ];

    /// The word of the query parameter.
    pub fn as_str(self) -> &'static str {
        match self {
            LoginError::Cancelled => "cancelled",
            LoginError::Expired => "expired",
            LoginError::State => "state",
            LoginError::Issuer => "issuer",
            LoginError::Exchange => "exchange",
            LoginError::Token => "token",
            LoginError::SignupClosed => "signup_closed",
            LoginError::Unavailable => "unavailable",
        }
    }

    /// The code a word names, for the codes `meldframe-oidc` and the client give (`OidcError::login_error`,
    /// `CallbackError::login_error`).
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == word)
    }

    /// The code of a failure of the client: the one it names, and `unavailable` for a word that is not one of the
    /// eight (it cannot be, and a person who meets one can only try again).
    pub(crate) fn of_client(error: &crate::OidcError) -> Self {
        Self::parse(error.login_error()).unwrap_or(LoginError::Unavailable)
    }
}

fn plain(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// A `303` to `location` (a path of this origin, or the provider's authorization URL) that sets and clears the
/// `cookies`.
pub(crate) fn redirect(location: &str, cookies: impl IntoIterator<Item = HeaderValue>) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::SEE_OTHER;
    let headers = response.headers_mut();
    match HeaderValue::from_str(location) {
        Ok(value) => headers.insert(header::LOCATION, value),
        // A location that is not a header value cannot come from a path that passed the rules; fail to the root.
        Err(_) => headers.insert(header::LOCATION, HeaderValue::from_static("/")),
    };
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    for cookie in cookies {
        headers.append(header::SET_COOKIE, cookie);
    }
    plain(response)
}

/// The sign-in failed with `code`: back to the page with the code and nothing else.
pub(crate) fn failed(code: LoginError, cookies: impl IntoIterator<Item = HeaderValue>) -> Response {
    redirect(&format!("/?login_error={}", code.as_str()), cookies)
}

/// A JSON error: the shape and the codes of the other routes.
pub(crate) fn error(status: StatusCode, code: &str, message: &str, retryable: bool) -> Response {
    let body = json!({"error": {"code": code, "message": message, "retryable": retryable}});
    let mut response = Response::new(Body::from(body.to_string()));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    plain(response)
}

/// `429`, with the seconds to wait.
pub(crate) fn rate_limited(retry_after: Duration) -> Response {
    let mut response = error(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        "too many requests from this address; wait and try again",
        true,
    );
    let seconds = retry_after.as_millis().div_ceil(1000).max(1);
    if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

/// `403`: a request that signs in by cookie did not come from the page of this server.
pub(crate) fn origin_not_allowed() -> Response {
    error(
        StatusCode::FORBIDDEN,
        "origin_not_allowed",
        "this request must come from the page of this server",
        false,
    )
}

/// `405` for a method this route does not take, with the ones it does.
pub(crate) fn method_not_allowed(allow: &'static str) -> Response {
    let mut response = error(
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "this method is not allowed here",
        false,
    );
    response
        .headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static(allow));
    response
}

/// `413`: a body that has no place on this route.
pub(crate) fn too_large() -> Response {
    error(
        StatusCode::PAYLOAD_TOO_LARGE,
        "too_large",
        "this route takes no body",
        false,
    )
}

/// `200` with a JSON body.
pub(crate) fn json(body: String) -> Response {
    let mut response = Response::new(Body::from(body));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    plain(response)
}

/// `401`: the cookie of the request is no session. `clear` drops a cookie the browser sent that is not one.
pub(crate) fn unauthenticated(clear: Option<HeaderValue>) -> Response {
    let mut response = error(
        StatusCode::UNAUTHORIZED,
        "unauthenticated",
        "there is no signed-in session; sign in",
        false,
    );
    if let Some(cookie) = clear {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

/// `503`: the store cannot say whether the session is one. The cookie is kept: a good session must survive an outage.
pub(crate) fn unavailable() -> Response {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        "the server cannot answer now; try again in a moment",
        true,
    )
}
