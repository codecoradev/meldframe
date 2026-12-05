//! What a request says of its caller (the bearer token and the client version), with the seam of `meldframe-auth` re-exported beside it.

use crate::reply::{Failure, Reply};
use axum::http::{HeaderMap, Method, header};
use meldframe_auth::{cookie_value, origin_ok, origin_required};

pub use meldframe_auth::{
    AuthError, AuthFuture, Authenticator, Credential, DEV_PERSONS_VAR, DevPersons, DevTokens,
    DevTokensRefused, Identity, LookupFuture, MAX_PERSONS, MIN_TOKEN_LEN, OriginError,
    PersonsError, PublicOrigin, RevocationBus, Revoked, SessionAuthenticator, SessionLimits,
    SessionLookup, SessionRecord, SessionRef, SpecError, WallClock, check_dev_listen,
    check_dev_tokens_allowed, dev_tokens_warning,
};

/// The token of exactly one `Authorization: Bearer <token>` header; the scheme is case-insensitive.
pub fn bearer(h: &HeaderMap) -> Option<&str> {
    let mut all = h.get_all(header::AUTHORIZATION).iter();
    let (Some(v), None) = (all.next(), all.next()) else {
        return None;
    };
    let (scheme, token) = v.to_str().ok()?.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

/// Which credentials a route takes. `/mcp` takes an agent's bearer token only; every other route takes a bearer
/// token or the session cookie of a person, and then needs the method of the request to hold a cookie to the
/// `Origin` rule.
#[derive(Clone, Copy)]
pub(crate) enum Via<'m> {
    Any(&'m Method),
    BearerOnly,
}

/// The credential a request carries, read once for every route (ADR-0022).
///
/// A request with an `Authorization` header is judged by that header alone, and the cookie is never looked at:
/// the header is a bearer token, or it is no credential (a repeated, empty or other scheme is refused, and a good
/// cookie beside it is no second chance), and an agent's request needs no `Origin`. Without one, the session
/// cookie is read under the rules of `meldframe-auth` where a public origin is configured (with none there is no
/// name to look for, so no cookie is a credential), a cookie header that breaks a rule is no credential, and a
/// request that is not a GET or a HEAD, or that asks to upgrade the connection, must come from the page of the
/// server: an `Origin` equal to the public origin, or none and `Sec-Fetch-Site: same-origin`, else `403
/// origin_not_allowed` before the authenticator is asked and before any body is read.
pub(crate) fn credential<'h>(
    public: Option<&PublicOrigin>,
    via: Via<'_>,
    headers: &'h HeaderMap,
) -> Result<Credential<'h>, Reply> {
    if headers.contains_key(header::AUTHORIZATION) {
        return bearer(headers)
            .map(Credential::bearer)
            .ok_or_else(Reply::unauthenticated);
    }
    let (Some(public), Via::Any(method)) = (public, via) else {
        return Err(Reply::unauthenticated());
    };
    let lines = headers.get_all(header::COOKIE).iter().map(|v| v.as_bytes());
    let Ok(Some(value)) = cookie_value(public.session_cookie(), lines) else {
        return Err(Reply::unauthenticated());
    };
    if origin_required(method.as_str(), headers.contains_key(header::UPGRADE)) {
        let origin = headers.get_all(header::ORIGIN).iter().map(|v| v.as_bytes());
        let site = headers
            .get_all("sec-fetch-site")
            .iter()
            .map(|v| v.as_bytes());
        if !origin_ok(public, origin, site) {
            return Err(Reply::origin_not_allowed());
        }
    }
    Ok(Credential::cookie(value))
}

/// The request header in which a client states its version, as `major.minor.patch` (E8.1.8). It is only what the client
/// says it is: the kind it is judged as comes from the credential.
pub const CLIENT_VERSION_HEADER: &str = "x-meldframe-client-version";

/// What the request states as its version: `None` when there is no such header, the text of the one header otherwise.
/// A header that is repeated, or is not text, is stated as an empty text, which is no version: a client cannot pass by
/// sending a good value beside a bad one.
pub(crate) fn client_version(h: &HeaderMap) -> Option<&str> {
    let mut all = h.get_all(CLIENT_VERSION_HEADER).iter();
    let first = all.next()?;
    match (all.next(), first.to_str()) {
        (None, Ok(text)) => Some(text),
        _ => Some(""),
    }
}

/// What a caller is told when the seam gave no identity: a credential that is not valid is `unauthenticated` (401,
/// with its challenge), and an authenticator that cannot answer is `unavailable` (503, retryable), never 401, so a
/// client keeps a good credential through an outage. The reason goes to the server's standard error, as the other
/// modules of this crate log what the caller must not read, and never to the caller; it holds no credential.
pub(crate) fn refusal(e: AuthError) -> Reply {
    match e {
        AuthError::Unauthenticated => Reply::unauthenticated(),
        AuthError::Unavailable(why) => {
            eprintln!("meldframe-http: identity unavailable: {why}");
            Reply::failure(&Failure::Unavailable(why))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;

    async fn seen(r: Reply) -> (u16, Option<String>, serde_json::Value) {
        let r = r.into_response();
        let status = r.status().as_u16();
        let challenge = r
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .map(|v| v.to_str().unwrap().to_owned());
        let body = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        (status, challenge, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn an_invalid_credential_is_401_with_its_challenge() {
        let (status, challenge, body) = seen(refusal(AuthError::Unauthenticated)).await;
        assert_eq!(status, 401);
        assert_eq!(challenge.as_deref(), Some("Bearer"));
        assert_eq!(body["error"]["code"], "unauthenticated");
        assert_eq!(body["error"]["retryable"], false);
    }

    /// An outage is not a wrong credential: 503, retryable, no challenge, and the reason stays out of the body.
    #[tokio::test]
    async fn an_unreachable_provider_is_503_unavailable_and_never_says_why() {
        let (status, challenge, body) = seen(refusal(AuthError::Unavailable(
            "jwks at 10.0.0.7 timed out".into(),
        )))
        .await;
        assert_eq!(status, 503);
        assert_eq!(challenge, None);
        assert_eq!(body["error"]["code"], "unavailable");
        assert_eq!(body["error"]["retryable"], true);
        assert!(!body.to_string().contains("10.0.0.7"), "{body}");
    }
}
