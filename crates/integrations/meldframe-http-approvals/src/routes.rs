//! The two routes and what each does before it asks the [`Approver`].
//!
//! The order of work for every call is the transport's: the per-address budget, the credential (the session cookie, which
//! a `POST` must bring from the page of the server: anything else is `403 origin_not_allowed` before the authenticator is
//! asked and before any body is read), the person's own budget, and only then the id, the content type and the body. A
//! credential that is not a person's session is `403 person_required`, whatever else is true of it: a request with an
//! `Authorization` header is judged by that header alone, so a bearer token, an agent's or a development token that
//! names a person alike, is refused here and its cookie, if it sent one, is not looked at. The workspace and the person
//! come from the credential and never from the request.

use crate::approver::Approver;
use crate::fail::{Fail, method_not_allowed, ok};
use crate::wire::{MAX_BODY, MAX_LISTED, parse_decision, valid_id, view};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Path, Request, State, rejection::PathRejection};
use axum::http::{StatusCode, header, request::Parts};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use meldframe_http::{Shared, peer};
use meldframe_principal::Principal;
use serde_json::json;
use std::sync::Arc;

/// The list of a person's approvals.
pub const LIST_PATH: &str = "/v1/approvals";
/// The answer to one approval, with its id in place of `{id}`.
pub const DECISION_PATH: &str = "/v1/approvals/{id}/decision";

struct Routed {
    shared: Arc<Shared>,
    approver: Arc<dyn Approver>,
}

/// The routes, to merge with the others of a `Shared`: `GET /v1/approvals` and `POST /v1/approvals/{id}/decision`.
pub fn routes(shared: Arc<Shared>, approver: Arc<dyn Approver>) -> Router {
    Router::new()
        .route(LIST_PATH, get(list).fallback(only_get))
        .route(DECISION_PATH, post(decide).fallback(only_post))
        .with_state(Arc::new(Routed { shared, approver }))
}

async fn only_get() -> Response {
    method_not_allowed("GET, HEAD")
}

async fn only_post() -> Response {
    method_not_allowed("POST")
}

/// The address of the call, its head and its body, taken apart at once: the body is not `Sync`, so the request itself is
/// never held across an await.
fn split(req: Request<Body>) -> (String, Parts, Body) {
    let ip = peer(&req);
    let (head, payload) = req.into_parts();
    (ip, head, payload)
}

/// The person, or the answer that refuses the caller. Nothing of the request is read beyond its headers.
async fn caller(s: &Routed, ip: &str, head: &Parts) -> Result<Principal, Response> {
    let who = (s.shared)
        .page_caller(ip, &head.method, &head.headers)
        .await
        .map_err(IntoResponse::into_response)?;
    // The kind is the credential's, and a token is not a sign-in (ADR-0022): a development token can be a person.
    if head.headers.contains_key(header::AUTHORIZATION) || who.as_person().is_none() {
        return Err(Fail::PersonRequired.into_response());
    }
    Ok(who)
}

/// `GET /v1/approvals`: what waits for the person in the workspace of their credential, oldest first.
async fn list(State(s): State<Arc<Routed>>, req: Request<Body>) -> Response {
    let (ip, head, _) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    if declares_a_body(&head) {
        return Fail::BadRequest("this call takes no body").into_response();
    }
    let (approver, asker) = (s.approver.clone(), who.clone());
    let job = move || asker.as_person().map(|person| approver.pending(person));
    match s.shared.blocking(&who, job).await {
        Err(reply) => reply.into_response(),
        Ok(None) => Fail::PersonRequired.into_response(),
        Ok(Some(all)) => {
            let total = all.len();
            let shown: Vec<_> = all.iter().take(MAX_LISTED).map(view).collect();
            ok(StatusCode::OK, json!({"approvals": shown, "total": total}))
        }
    }
}

/// `POST /v1/approvals/{id}/decision` with `{"decision": "approve" | "deny"}`: the person's answer, once.
async fn decide(
    State(s): State<Arc<Routed>>,
    path: Result<Path<String>, PathRejection>,
    req: Request<Body>,
) -> Response {
    let (ip, head, payload) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    let (id, approved) = match asked(&s, path, &head, payload).await {
        Ok(asked) => asked,
        Err(fail) => return fail.into_response(),
    };
    let (approver, asker, which) = (s.approver.clone(), who.clone(), id.clone());
    let job = move || {
        let person = asker.as_person().ok_or(Fail::PersonRequired)?;
        approver
            .decide(person, &which, approved)
            .map_err(Fail::from)
    };
    match s.shared.blocking(&who, job).await {
        Err(reply) => reply.into_response(),
        Ok(Err(fail)) => fail.into_response(),
        Ok(Ok(state)) => ok(
            StatusCode::OK,
            json!({"approval": {"id": id, "state": state.as_str()}}),
        ),
    }
}

/// The id and the answer of a call that has both: the id in the shape `Approvals` makes, the body of at most
/// [`MAX_BODY`] bytes of `application/json` that says exactly one decision.
async fn asked(
    s: &Routed,
    path: Result<Path<String>, PathRejection>,
    head: &Parts,
    payload: Body,
) -> Result<(String, bool), Fail> {
    let Ok(Path(id)) = path else {
        return Err(Fail::BadRequest(
            "the approval id in the path is not readable",
        ));
    };
    if !valid_id(&id) {
        return Err(Fail::BadRequest("this is not the id of an approval"));
    }
    if !is_json(head) {
        return Err(Fail::NotJson);
    }
    let declared = (head.headers.get(header::CONTENT_LENGTH))
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    if declared.is_some_and(|n| n > MAX_BODY) {
        return Err(Fail::TooLarge(MAX_BODY));
    }
    let bytes = match tokio::time::timeout(s.shared.body_timeout, to_bytes(payload, MAX_BODY)).await
    {
        Err(_) => return Err(Fail::Timeout),
        Ok(Err(_)) => return Err(Fail::TooLarge(MAX_BODY)),
        Ok(Ok(bytes)) => bytes,
    };
    Ok((id, parse_decision(&bytes)?))
}

/// Exactly one `Content-Type`, and its media type is `application/json` (parameters such as a charset are allowed).
fn is_json(head: &Parts) -> bool {
    let mut types = head.headers.get_all(header::CONTENT_TYPE).iter();
    let (Some(one), None) = (types.next(), types.next()) else {
        return false;
    };
    one.to_str()
        .ok()
        .and_then(|v| v.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
}

/// A body is declared by a `Content-Length` that is not zero or does not parse, two of them, or a `Transfer-Encoding`.
fn declares_a_body(head: &Parts) -> bool {
    if head.headers.contains_key(header::TRANSFER_ENCODING) {
        return true;
    }
    let mut lengths = head.headers.get_all(header::CONTENT_LENGTH).iter();
    match (lengths.next(), lengths.next()) {
        (None, _) => false,
        (Some(one), None) => one.to_str().ok().and_then(|t| t.parse::<u64>().ok()) != Some(0),
        (Some(_), Some(_)) => true,
    }
}
