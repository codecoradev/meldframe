//! What a caller is told when a route of the grants refuses: the transport's one JSON shape,
//! `{"error": {"code", "message", "retryable"}}`, and the codes of `docs/error-codes.md`. Nothing of a token, a client
//! id or a person's subject is in any of them, and the store's own reason goes to the server's standard error only.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use meldframe_identity::IdentityError;
use serde_json::{Value, json};

/// A refusal: its status, its stable code, words for a person, and whether the same call can work later.
#[derive(Debug)]
pub(crate) struct Fail {
    status: StatusCode,
    code: &'static str,
    message: String,
    retryable: bool,
    /// The state the grant is in, for `grant_wrong_state`, as a field a client reads and not only words.
    state: Option<&'static str>,
}

impl Fail {
    pub(crate) fn new(
        status: StatusCode,
        code: &'static str,
        message: impl Into<String>,
        retryable: bool,
    ) -> Self {
        Fail {
            status,
            code,
            message: message.into(),
            retryable,
            state: None,
        }
    }

    /// An agent's credential, or a person with no `person:` actor, reached a route that is for people.
    pub(crate) fn person_required() -> Self {
        Fail::new(
            StatusCode::FORBIDDEN,
            "person_required",
            "only a signed-in person decides which agents act for them; an agent cannot",
            false,
        )
    }

    pub(crate) fn bad_request(why: impl Into<String>) -> Self {
        Fail::new(StatusCode::BAD_REQUEST, "bad_request", why, false)
    }

    pub(crate) fn not_found() -> Self {
        Fail::new(
            StatusCode::NOT_FOUND,
            "grant_not_found",
            "this account has no such agent grant",
            false,
        )
    }

    pub(crate) fn too_large(max: usize) -> Self {
        Fail::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            format!("the request is larger than {max} bytes"),
            false,
        )
    }

    pub(crate) fn request_timeout() -> Self {
        Fail::new(
            StatusCode::REQUEST_TIMEOUT,
            "request_timeout",
            "the request body took too long to arrive",
            true,
        )
    }

    pub(crate) fn cap_not_allowed() -> Self {
        Fail::new(
            StatusCode::FORBIDDEN,
            "cap_not_allowed",
            "a person cannot give an agent more than they may do themselves",
            false,
        )
    }

    fn unavailable() -> Self {
        Fail::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            "the server cannot take this call now; try again later",
            true,
        )
    }

    fn internal() -> Self {
        Fail::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the call failed inside the server",
            true,
        )
    }

    /// The body of the answer, as the transport writes it.
    fn body(&self) -> Value {
        let mut body = json!({"error": {
            "code": self.code, "message": self.message, "retryable": self.retryable}});
        if let Some(state) = self.state {
            body["error"]["state"] = json!(state);
        }
        body
    }
}

impl From<IdentityError> for Fail {
    fn from(e: IdentityError) -> Self {
        match e {
            IdentityError::UnknownGrant => Fail::not_found(),
            IdentityError::WrongState(state) => {
                let mut f = Fail::new(
                    StatusCode::CONFLICT,
                    "grant_wrong_state",
                    format!(
                        "the grant is {}, and this cannot be done to it",
                        state.as_str()
                    ),
                    false,
                );
                f.state = Some(state.as_str());
                f
            }
            IdentityError::NotRetryable(state) => {
                let mut f = Fail::new(
                    StatusCode::CONFLICT,
                    "revoke_not_retryable",
                    format!(
                        "the revoke at the sign-in provider is {}, and cannot be tried again",
                        state.as_str()
                    ),
                    false,
                );
                f.state = Some(state.as_str());
                f
            }
            IdentityError::GrantLimit => Fail::new(
                StatusCode::CONFLICT,
                "grant_limit",
                "this person has the most agents connected that Meldframe allows; remove one first",
                false,
            ),
            IdentityError::Disabled => Fail::new(
                StatusCode::FORBIDDEN,
                "person_disabled",
                "this person is disabled",
                false,
            ),
            IdentityError::UnknownPerson => Fail::person_required(),
            // The store's reason is for the log, not for the caller.
            IdentityError::Unavailable => {
                eprintln!("meldframe-http-grants: the identity store is not available");
                Fail::unavailable()
            }
            other => {
                eprintln!("meldframe-http-grants: unexpected store refusal: {other}");
                Fail::internal()
            }
        }
    }
}

/// Every answer of these routes is for one person and never cached.
fn no_store(mut res: Response) -> Response {
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        no_store((self.status, axum::Json(self.body())).into_response())
    }
}

/// A success: `status` and a JSON body.
pub(crate) fn ok(status: StatusCode, body: Value) -> Response {
    no_store((status, axum::Json(body)).into_response())
}

/// `204 No Content` (a revoke).
pub(crate) fn no_content() -> Response {
    no_store(StatusCode::NO_CONTENT.into_response())
}

/// An answer the shared checks refused (the budget, the credential, the origin), with the same header.
pub(crate) fn refused(reply: meldframe_http::Reply) -> Response {
    no_store(reply.into_response())
}
