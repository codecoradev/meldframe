//! What a request says of its caller (the bearer token and the client version), with the seam of `meldframe-auth` re-exported beside it.

use crate::reply::{Failure, Reply};
use axum::http::{HeaderMap, Method, header};
use meldframe_auth::{cookie_value, origin_ok, origin_required};

pub use meldframe_auth::{
    AuthError, AuthFuture, Authenticator, Credential, DEV_PERSONS_VAR, Denial, DevPersons,
    DevTokens, DevTokensRefused, Identity, LookupFuture, MAX_PERSONS, MIN_TOKEN_LEN, OriginError,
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
/// with its challenge), a good one whose agent has no standing grant is one of the four `grant_*` codes (403, no
/// challenge, so a client does not start authorization again), and an authenticator that cannot answer is
/// `unavailable` (503, retryable), never 401, so a client keeps a good credential through an outage. The reason goes to the server's standard error, as the other
/// modules of this crate log what the caller must not read, and never to the caller; it holds no credential.
pub(crate) fn refusal(e: AuthError) -> Reply {
    match e {
        AuthError::Unauthenticated => Reply::token_refused(),
        AuthError::Denied(denial) => Reply::grant_denied(denial),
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

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (name, value) in pairs {
            h.append(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                axum::http::HeaderValue::from_str(value).unwrap(),
            );
        }
        h
    }

    /// A challenger that says which kind of 401 it was asked about, so a test reads the kind off the header.
    fn kinds() -> crate::Challenger {
        crate::Challenger::new(|why| {
            let word = match why {
                crate::Unauthenticated::Missing => "Bearer missing",
                crate::Unauthenticated::Invalid => "Bearer invalid",
            };
            Some(axum::http::HeaderValue::from_static(word))
        })
    }

    /// What a 401 says it is, as the challenger saw it: `missing`, `invalid`, or the bare scheme when it was asked
    /// about nothing it knows.
    async fn kind_of(r: Reply) -> (u16, Option<String>) {
        let (status, challenge, _) = seen(r.challenged(&kinds())).await;
        (status, challenge)
    }

    /// RFC 6750 section 3.1: a request with no bearer credential to judge is told where to authenticate and nothing of
    /// an error; a token that was sent and refused is told it is not valid. Both are the same code and words in the
    /// body, so the body never tells a token that does not exist from one that expired.
    #[tokio::test]
    async fn the_two_kinds_of_401_are_told_apart_by_their_challenge_only() {
        let origin = PublicOrigin::parse("https://meldframe.example").unwrap();
        let wrong_forms: [(&str, Vec<(&str, &str)>); 9] = [
            ("no header", vec![]),
            (
                "another scheme",
                vec![("authorization", "Basic dXNlcjpwdw==")],
            ),
            ("the scheme alone", vec![("authorization", "Bearer")]),
            ("an empty token", vec![("authorization", "Bearer ")]),
            ("only spaces", vec![("authorization", "Bearer    ")]),
            (
                "a repeated header",
                vec![
                    ("authorization", "Bearer a-token"),
                    ("authorization", "Bearer a-token"),
                ],
            ),
            (
                "a repeated empty header",
                vec![("authorization", ""), ("authorization", "")],
            ),
            ("a cookie alone", vec![("cookie", "__Host-mf_sid=abc")]),
            (
                "a cookie beside another scheme",
                vec![
                    ("cookie", "__Host-mf_sid=abc"),
                    ("authorization", "Token abc"),
                ],
            ),
        ];
        for (what, pairs) in wrong_forms {
            for public in [None, Some(&origin)] {
                let refused = credential(public, Via::BearerOnly, &headers(&pairs))
                    .map(|_| ())
                    .expect_err(what);
                assert_eq!(
                    kind_of(refused).await,
                    (401, Some("Bearer missing".into())),
                    "{what}"
                );
            }
        }
        // A credential that is there is no 401 at all; the authenticator's refusal of it is the other kind.
        assert!(
            credential(
                None,
                Via::BearerOnly,
                &headers(&[("authorization", "bearer a-token")])
            )
            .is_ok()
        );
        assert_eq!(
            kind_of(refusal(AuthError::Unauthenticated)).await,
            (401, Some("Bearer invalid".into()))
        );
    }

    /// A refusal that is not a 401 has nothing to challenge, and one that nobody gave a challenger to keeps the bare
    /// scheme it always had.
    #[tokio::test]
    async fn only_a_401_takes_a_challenge_and_without_one_it_stays_bare() {
        let outage = refusal(AuthError::Unavailable("down".into()));
        assert_eq!(kind_of(outage).await, (503, None));
        assert_eq!(kind_of(Reply::origin_not_allowed()).await, (403, None));
        assert_eq!(
            kind_of(Reply::rate_limited(std::time::Duration::from_secs(1))).await,
            (429, None)
        );
        for refused in [Reply::unauthenticated(), Reply::token_refused()] {
            assert_eq!(seen(refused).await.1.as_deref(), Some("Bearer"));
        }
    }

    /// A challenge changes the header and nothing else: the status and the body are the same with and without one.
    #[tokio::test]
    async fn a_challenge_leaves_the_status_and_the_body_alone() {
        for make in [Reply::unauthenticated, Reply::token_refused] {
            let bare = seen(make()).await;
            let challenged = seen(make().challenged(&kinds())).await;
            assert_eq!((bare.0, &bare.2), (challenged.0, &challenged.2));
            assert_ne!(bare.1, challenged.1);
        }
    }

    /// A good token whose agent is not let in is a 403 with its own code and no challenge, whichever challenger the
    /// route has: a 401 would send the client through authorization in a loop (ADR-0022).
    #[tokio::test]
    async fn a_denied_grant_is_403_with_its_code_and_never_a_challenge() {
        use meldframe_auth::Denial;
        for denial in [
            Denial::GrantPending,
            Denial::GrantRevoked,
            Denial::GrantRequiresSignIn,
            Denial::GrantLimit,
        ] {
            let (status, challenge, body) = seen(refusal(AuthError::Denied(denial))).await;
            assert_eq!(status, 403, "{denial:?}");
            assert_eq!(challenge, None, "{denial:?}");
            assert_eq!(body["error"]["code"], denial.code());
            assert_eq!(body["error"]["retryable"], false);
            let (status, challenge) = kind_of(refusal(AuthError::Denied(denial))).await;
            assert_eq!((status, challenge), (403, None));
        }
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
