//! What a caller is told when a route of the approvals refuses: the transport's one JSON shape,
//! `{"error": {"code", "message", "retryable"}}`, and the codes of `docs/error-codes.md`. Nothing of a token, a cookie, a
//! person or an agent is in any of them, and the id the caller sent is never repeated.

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use meldframe_host::approvals::{AnswerError, ApprovalState, DecideError};
use serde_json::{Value, json};

/// A refusal.
#[derive(Debug)]
pub(crate) enum Fail {
    /// A bearer token, an agent's, or a credential that is not a person's reached a route that is for people.
    PersonRequired,
    /// The path, the body or the content type is not what the route takes; the words say which.
    BadRequest(&'static str),
    /// The body is not declared as JSON.
    NotJson,
    TooLarge(usize),
    Timeout,
    /// No approval of the person's workspace has this id.
    NotFound,
    /// The approval was opened by the actor that is answering.
    OwnRequest,
    /// The approval is not pending any more: it was answered, used or ran out.
    NotPending(ApprovalState),
}

impl From<AnswerError> for Fail {
    fn from(e: AnswerError) -> Self {
        match e {
            AnswerError::OwnRequest { .. } => Fail::OwnRequest,
            AnswerError::Decide(DecideError::Unknown { .. }) => Fail::NotFound,
            AnswerError::Decide(DecideError::NotPending { state, .. }) => Fail::NotPending(state),
            AnswerError::Decide(DecideError::Expired { .. }) => {
                Fail::NotPending(ApprovalState::Expired)
            }
        }
    }
}

/// An answer with `status` and `body` as JSON. An approval is about a person's agents: nothing of it is kept by a cache.
pub(crate) fn ok(status: StatusCode, body: Value) -> Response {
    let mut response = Response::new(Body::from(body.to_string()));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// `405` for a method the route does not take, with the ones it does.
pub(crate) fn method_not_allowed(allow: &'static str) -> Response {
    let error = json!({
        "code": "method_not_allowed",
        "message": "this method is not allowed here",
        "retryable": false,
    });
    let mut response = ok(StatusCode::METHOD_NOT_ALLOWED, json!({"error": error}));
    response
        .headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static(allow));
    response
}

/// The refusal: `status`, and the error object with the members of `extra` added.
fn refuse(status: u16, code: &str, message: &str, retryable: bool, extra: Value) -> Response {
    let mut error = json!({"code": code, "message": message, "retryable": retryable});
    if let (Some(into), Some(from)) = (error.as_object_mut(), extra.as_object()) {
        into.extend(from.clone());
    }
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    ok(status, json!({"error": error}))
}

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        let none = Value::Null;
        match self {
            Fail::PersonRequired => refuse(
                403,
                "person_required",
                "only a signed-in person answers an approval; an agent cannot, and a token is not a sign-in",
                false,
                none,
            ),
            Fail::BadRequest(why) => refuse(400, "bad_request", why, false, none),
            Fail::NotJson => refuse(
                415,
                "unsupported_media_type",
                "send the body as application/json",
                false,
                none,
            ),
            Fail::TooLarge(max) => refuse(
                413,
                "too_large",
                &format!("the request is larger than {max} bytes"),
                false,
                none,
            ),
            Fail::Timeout => refuse(
                408,
                "request_timeout",
                "the request body took too long to arrive",
                true,
                none,
            ),
            Fail::NotFound => refuse(
                404,
                "approval_not_found",
                "this workspace has no such approval",
                false,
                none,
            ),
            Fail::OwnRequest => refuse(
                403,
                "approval_own_request",
                "an actor does not answer the approval it asked for",
                false,
                none,
            ),
            Fail::NotPending(state) => refuse(
                409,
                "approval_not_pending",
                "this approval has been answered, used or has run out; it takes no answer now",
                false,
                json!({"state": state.as_str()}),
            ),
        }
    }
}
