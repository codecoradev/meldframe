//! `GET` and `POST /v1/files`, `PATCH` and `DELETE /v1/files/{file}` (ADR-0029). Each takes the path of the other page routes:
//! the per-address bucket, the credential (a bearer token, or the session cookie with the `Origin` rule on a write), the
//! per-principal bucket, then the service. The body is JSON of a few short fields, refused when it is not declared as
//! `application/json` (415), is larger than [`MAX_BODY`], takes too long, has a member that is not listed or is not an
//! object; every answer is `no-store`.
//!
//! The answers: `GET` `{"files": [...], "next"?}`, `POST` `201 {"file": ...}`, `PATCH` `{"file": ...}`, `DELETE`
//! `{"id", "ops", "bytes"}` (what was freed).

use super::service::Files;
use crate::adapter::Fail;
use crate::{Reply, peer};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch};
use axum::{Json, Router, body::Body};
use meldframe_host::Principal;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

/// A few short fields. A `create` body at its worst holds a file id of 128 ASCII bytes (6 bytes each as `\uXXXX` escapes, 768)
/// and a File title of 128 four-byte characters (a surrogate pair of escapes is 12 bytes each, 1,536), 2,304 bytes with the
/// member names, so 4,096 admits any valid body however it is escaped. Far below the server's body limit.
pub(super) const MAX_BODY: usize = 4096;

pub(super) fn routes(files: Arc<Files>) -> Router {
    Router::new()
        .route("/v1/files", get(list).post(create))
        .route("/v1/files/{file}", patch(rename).delete(delete))
        .with_state(files)
}

fn answer(status: StatusCode, body: Value) -> Response {
    let mut r = (status, Json(body)).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn done(r: Result<Value, Fail>, ok: StatusCode) -> Response {
    match r {
        Ok(body) => answer(ok, body),
        Err(f) => answer(f.status, f.body),
    }
}

/// The principal of a request, given the parts of it that outlive an await (a `Body` is not `Sync`, so the request itself
/// cannot be borrowed across one).
async fn caller(
    files: &Files,
    ip: String,
    method: &Method,
    headers: &HeaderMap,
) -> Result<Principal, Response> {
    files
        .shared()
        .page_caller(&ip, method, headers)
        .await
        .map_err(|reply| {
            let mut r = reply.into_response();
            r.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        })
}

/// Exactly one `Content-Type` header, whose media type (before any parameter) is `application/json`.
fn declared_json(headers: &HeaderMap) -> bool {
    let all: Vec<&HeaderValue> = headers.get_all(header::CONTENT_TYPE).iter().collect();
    match all.as_slice() {
        [one] => one.to_str().is_ok_and(|v| {
            v.split(';')
                .next()
                .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"))
        }),
        _ => false,
    }
}

/// The body as a JSON object, within [`MAX_BODY`] bytes and the body time limit.
async fn read_object(
    files: &Files,
    req: Request<Body>,
) -> Result<serde_json::Map<String, Value>, Fail> {
    let shared = files.shared();
    if !declared_json(req.headers()) {
        return Err(Fail::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
            "the body must be declared as application/json",
            false,
        ));
    }
    let read = axum::body::to_bytes(req.into_body(), MAX_BODY);
    let bytes = match tokio::time::timeout(shared.body_timeout, read).await {
        Ok(Ok(bytes)) => bytes,
        Err(_) => return Err(Fail::from(Reply::request_timeout())),
        Ok(Err(_)) => {
            return Err(Fail::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                &format!("the request is larger than {MAX_BODY} bytes"),
                false,
            ));
        }
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(Fail::new(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "the body must be a JSON object",
            false,
        )),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    limit: Option<String>,
    after: Option<String>,
}

async fn list(State(files): State<Arc<Files>>, req: Request<Body>) -> Response {
    let who = match caller(&files, peer(&req), req.method(), req.headers()).await {
        Ok(who) => who,
        Err(r) => return r,
    };
    let query = req.uri().query().unwrap_or("");
    let parsed: Result<ListQuery, _> = serde_urlencoded::from_str(query);
    let Ok(q) = parsed else {
        let f = Fail::invalid("the query takes limit and after only");
        return answer(f.status, f.body);
    };
    // A limit that is not digits is as wrong as one out of range: the service holds it to 1..=100.
    let limit = match q.limit.as_deref() {
        None => None,
        Some(l) => match l.parse::<usize>() {
            Ok(n) if l.bytes().all(|b| b.is_ascii_digit()) => Some(n),
            _ => Some(0),
        },
    };
    done(
        files.list(&who, limit, q.after.as_deref()).await,
        StatusCode::OK,
    )
}

/// Read a member that is a string, or null, or absent.
fn text(map: &mut serde_json::Map<String, Value>, key: &str) -> Result<Option<String>, Fail> {
    match map.remove(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(Fail::invalid(&format!("{key} is text"))),
    }
}

fn only(map: &serde_json::Map<String, Value>, allowed: &str) -> Result<(), Fail> {
    match map.keys().next() {
        None => Ok(()),
        Some(_) => Err(Fail::invalid(&format!("the body takes {allowed} only"))),
    }
}

async fn create(State(files): State<Arc<Files>>, req: Request<Body>) -> Response {
    let who = match caller(&files, peer(&req), req.method(), req.headers()).await {
        Ok(who) => who,
        Err(r) => return r,
    };
    let made = async {
        let mut body = read_object(&files, req).await?;
        let (file, title) = (text(&mut body, "file")?, text(&mut body, "title")?);
        only(&body, "file and title")?;
        files.create(&who, file, title).await
    }
    .await;
    done(made, StatusCode::CREATED)
}

async fn rename(
    State(files): State<Arc<Files>>,
    Path(file): Path<String>,
    req: Request<Body>,
) -> Response {
    let who = match caller(&files, peer(&req), req.method(), req.headers()).await {
        Ok(who) => who,
        Err(r) => return r,
    };
    let named = async {
        let mut body = read_object(&files, req).await?;
        // The title is always sent, as text or as null: a body with no title is a mistake and not a clear.
        if !body.contains_key("title") {
            return Err(Fail::invalid("the body is {\"title\": text or null}"));
        }
        let title = text(&mut body, "title")?;
        only(&body, "title")?;
        files.rename(&who, file, title).await
    }
    .await;
    done(named, StatusCode::OK)
}

async fn delete(
    State(files): State<Arc<Files>>,
    Path(file): Path<String>,
    req: Request<Body>,
) -> Response {
    let who = match caller(&files, peer(&req), req.method(), req.headers()).await {
        Ok(who) => who,
        Err(r) => return r,
    };
    done(files.delete(&who, file).await, StatusCode::OK)
}
