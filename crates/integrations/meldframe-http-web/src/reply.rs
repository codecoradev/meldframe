//! The answers that are not a file: a refusal in the error shape of the API, never cached.

use axum::body::Body;
use axum::http::header::{ALLOW, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE};
use axum::http::{Method, StatusCode};
use axum::response::Response;

/// A refusal: the status, a stable code and a short message, as `{"error": {"code", "message", "retryable"}}`, the shape of
/// the API's transport errors (`docs/error-codes.md`). It says nothing about the path or the directory. A `HEAD` gets the
/// headers and no body.
pub fn refusal(method: &Method, status: StatusCode, code: &str, message: &str) -> Response {
    let body =
        format!(r#"{{"error":{{"code":"{code}","message":"{message}","retryable":false}}}}"#);
    let length = body.len();
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(body)
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, "application/json".parse().expect("static"));
    headers.insert(CACHE_CONTROL, "no-store".parse().expect("static"));
    headers.insert(CONTENT_LENGTH, length.into());
    response
}

pub fn not_found(method: &Method) -> Response {
    refusal(method, StatusCode::NOT_FOUND, "not_found", "No such file.")
}

pub fn bad_request(method: &Method) -> Response {
    refusal(
        method,
        StatusCode::BAD_REQUEST,
        "bad_request",
        "The path is not one this server serves.",
    )
}

pub fn too_long(method: &Method) -> Response {
    refusal(
        method,
        StatusCode::URI_TOO_LONG,
        "uri_too_long",
        "The path is too long.",
    )
}

pub fn internal(method: &Method) -> Response {
    refusal(
        method,
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "The file could not be read.",
    )
}

/// `405` with the methods that this server answers.
pub fn method_not_allowed(method: &Method) -> Response {
    let mut response = refusal(
        method,
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
        "Only GET and HEAD are served here.",
    );
    response
        .headers_mut()
        .insert(ALLOW, "GET, HEAD".parse().expect("static"));
    response
}

/// `416` for a range that starts past the end of a file of `len` bytes.
pub fn range_not_satisfiable(method: &Method, len: u64) -> Response {
    let mut response = refusal(
        method,
        StatusCode::RANGE_NOT_SATISFIABLE,
        "range_not_satisfiable",
        "The range starts past the end of the file.",
    );
    response.headers_mut().insert(
        CONTENT_RANGE,
        format!("bytes */{len}").parse().expect("ascii"),
    );
    response
}
