//! What a request says of its caller (the bearer token and the client version), with the seam of `meldframe-auth` re-exported beside it.

use crate::reply::{Failure, Reply};
use axum::http::{HeaderMap, header};

pub use meldframe_auth::{
    AsyncAuthenticator, AuthError, AuthFuture, Authenticator, Credential, DevTokens,
    DevTokensRefused, Identity, MIN_TOKEN_LEN, SpecError, check_dev_listen,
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
