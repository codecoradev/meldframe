//! The five routes and what each does before it touches the table.
//!
//! The order of work for every call is the transport's: the per-address budget, the credential (a bearer token, or the
//! session cookie, which a request that is not a `GET` or a `HEAD` must bring from the page of the server: anything else is
//! `403 origin_not_allowed` before the authenticator is asked and before any body is read), the person's own budget, and
//! only then the id and the body. A credential that is not a person's is `403 person_required`, whatever else is true of
//! it. The workspace and the person come from the credential and never from the request.

use crate::fail::{Fail, no_content, ok, refused};
use crate::service::{Decider, Grants};
use crate::wire::{MAX_BODY, cap_allowed, expect_empty, listing, parse_cap, view};
use axum::body::{Body, to_bytes};
use axum::extract::{Path, Request, State, rejection::PathRejection};
use axum::http::{StatusCode, header, request::Parts};
use axum::response::{IntoResponse, Response};
use meldframe_http::{Shared, peer};
use meldframe_identity::{Grant, GrantId, IdentityStore, PersonId};
use meldframe_principal::Principal;
use serde_json::json;
use std::sync::Arc;

pub(crate) struct Routed<S> {
    pub(crate) shared: Arc<Shared>,
    pub(crate) grants: Arc<Grants<S>>,
}

/// Who is asking: the principal (for the call's slot and its cap) and the person it is.
struct Who {
    principal: Principal,
    decider: Decider,
}

/// The address of the call, its head and its body, taken apart at once: the body is not `Sync`, so the request itself
/// is never held across an await.
fn split(req: Request<Body>) -> (String, Parts, Body) {
    let ip = peer(&req);
    let (head, payload) = req.into_parts();
    (ip, head, payload)
}

/// The caller, or the answer that refuses it. Nothing of the request is read beyond its headers.
async fn caller<S: Send>(s: &Routed<S>, ip: &str, head: &Parts) -> Result<Who, Response> {
    let principal = s
        .shared
        .page_caller(ip, &head.method, &head.headers)
        .await
        .map_err(refused)?;
    // The kind is the credential's: a person, or nothing here.
    if principal.as_person().is_none() {
        return Err(Fail::person_required().into_response());
    }
    let Some(person) = PersonId::from_actor(&principal.actor) else {
        return Err(Fail::person_required().into_response());
    };
    let decider = Decider {
        person,
        workspace: principal.workspace.clone(),
    };
    Ok(Who { principal, decider })
}

/// The id in the path, in the shape this crate makes; anything else is refused before the table is asked.
fn grant_id(path: Result<Path<String>, PathRejection>) -> Result<GrantId, Fail> {
    let Ok(Path(text)) = path else {
        return Err(Fail::bad_request(
            "the grant id in the path is not readable",
        ));
    };
    GrantId::parse(&text).map_err(|_| Fail::bad_request("this is not the id of a grant"))
}

/// The body, at most [`MAX_BODY`] bytes, within the body time limit. Refused by its declared length before it is read.
async fn body<S>(s: &Routed<S>, head: &Parts, body: Body) -> Result<Vec<u8>, Fail> {
    let declared = head
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    if declared.is_some_and(|n| n > MAX_BODY) {
        return Err(Fail::too_large(MAX_BODY));
    }
    match tokio::time::timeout(s.shared.body_timeout, to_bytes(body, MAX_BODY)).await {
        Err(_) => Err(Fail::request_timeout()),
        Ok(Err(_)) => Err(Fail::too_large(MAX_BODY)),
        Ok(Ok(bytes)) => Ok(bytes.to_vec()),
    }
}

/// Runs a decision on the blocking pool under the call's slot and time limit; what the shared checks refuse is answered
/// as they say, and what the table refuses as `Fail` words.
async fn decide<S: Send + 'static>(
    s: &Routed<S>,
    who: &Who,
    job: impl FnOnce() -> Result<Grant, meldframe_identity::IdentityError> + Send + 'static,
) -> Result<Grant, Response> {
    match s.shared.blocking(&who.principal, job).await {
        Err(reply) => Err(refused(reply)),
        Ok(Err(e)) => Err(Fail::from(e).into_response()),
        Ok(Ok(grant)) => Ok(grant),
    }
}

/// `GET /v1/grants`: the person's grants in the workspace of their credential.
pub(crate) async fn list<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Routed<S>>>,
    req: Request<Body>,
) -> Response {
    let (ip, head, _) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    let (grants, decider) = (s.grants.clone(), who.decider.clone());
    match s
        .shared
        .blocking(&who.principal, move || grants.list(&decider))
        .await
    {
        Err(reply) => refused(reply),
        Ok(Err(e)) => Fail::from(e).into_response(),
        Ok(Ok(all)) => {
            let total = all.len();
            let shown: Vec<_> = listing(all).iter().map(view).collect();
            ok(StatusCode::OK, json!({"grants": shown, "total": total}))
        }
    }
}

/// `POST /v1/grants/{id}/approve` with an optional `{"cap": [...]}`: Read only unless the person picks more.
pub(crate) async fn approve<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Routed<S>>>,
    path: Result<Path<String>, PathRejection>,
    req: Request<Body>,
) -> Response {
    let (ip, head, body) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    let (id, cap) = match with_cap(&s, &who, path, &head, body).await {
        Ok(parts) => parts,
        Err(fail) => return fail.into_response(),
    };
    let (grants, decider) = (s.grants.clone(), who.decider.clone());
    match decide(&s, &who, move || grants.approve(&decider, &id, cap)).await {
        Ok(grant) => ok(StatusCode::OK, json!({"grant": view(&grant)})),
        Err(response) => response,
    }
}

/// `POST /v1/grants/{id}/allow-again` with an optional `{"cap": [...]}`: the new grant, active.
pub(crate) async fn allow_again<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Routed<S>>>,
    path: Result<Path<String>, PathRejection>,
    req: Request<Body>,
) -> Response {
    let (ip, head, body) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    let (id, cap) = match with_cap(&s, &who, path, &head, body).await {
        Ok(parts) => parts,
        Err(fail) => return fail.into_response(),
    };
    let (grants, decider) = (s.grants.clone(), who.decider.clone());
    match decide(&s, &who, move || grants.allow_again(&decider, &id, cap)).await {
        Ok(grant) => ok(StatusCode::OK, json!({"grant": view(&grant)})),
        Err(response) => response,
    }
}

/// The id and the cap of a call that has both, the cap held to what the person may give.
async fn with_cap<S>(
    s: &Routed<S>,
    who: &Who,
    path: Result<Path<String>, PathRejection>,
    head: &Parts,
    payload: Body,
) -> Result<(GrantId, meldframe_identity::TierCap), Fail> {
    let id = grant_id(path)?;
    let cap = parse_cap(&body(s, head, payload).await?)?;
    if !cap_allowed(who.principal.tiers(), cap) {
        return Err(Fail::cap_not_allowed());
    }
    Ok((id, cap))
}

/// `POST /v1/grants/{id}/retry-revoke`: another call to the identity provider for a revoked grant, due now. The grant as
/// the screen shows it, with where the call stands.
pub(crate) async fn retry_revoke<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Routed<S>>>,
    path: Result<Path<String>, PathRejection>,
    req: Request<Body>,
) -> Response {
    let (ip, head, body) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    let id = match without_body(&s, path, &head, body).await {
        Ok(id) => id,
        Err(fail) => return fail.into_response(),
    };
    let (grants, decider) = (s.grants.clone(), who.decider.clone());
    match decide(&s, &who, move || grants.retry_revoke(&decider, &id)).await {
        Ok(grant) => ok(StatusCode::OK, json!({"grant": view(&grant)})),
        Err(response) => response,
    }
}

/// `POST /v1/grants/{id}/deny`: a pending grant is revoked, and the pair stays denied until Allow again.
pub(crate) async fn deny<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Routed<S>>>,
    path: Result<Path<String>, PathRejection>,
    req: Request<Body>,
) -> Response {
    let (ip, head, body) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    let id = match without_body(&s, path, &head, body).await {
        Ok(id) => id,
        Err(fail) => return fail.into_response(),
    };
    let (grants, decider) = (s.grants.clone(), who.decider.clone());
    match decide(&s, &who, move || grants.deny(&decider, &id)).await {
        Ok(grant) => ok(StatusCode::OK, json!({"grant": view(&grant)})),
        Err(response) => response,
    }
}

/// `DELETE /v1/grants/{id}`: an active grant is revoked, its sockets close, and the next call of its agent is
/// `403 grant_revoked`. `204`; the same call again is `204` too.
pub(crate) async fn revoke<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Routed<S>>>,
    path: Result<Path<String>, PathRejection>,
    req: Request<Body>,
) -> Response {
    let (ip, head, body) = split(req);
    let who = match caller(&s, &ip, &head).await {
        Ok(who) => who,
        Err(response) => return response,
    };
    let id = match without_body(&s, path, &head, body).await {
        Ok(id) => id,
        Err(fail) => return fail.into_response(),
    };
    let (grants, decider) = (s.grants.clone(), who.decider.clone());
    match decide(&s, &who, move || grants.revoke(&decider, &id)).await {
        Ok(_) => no_content(),
        Err(response) => response,
    }
}

/// The id of a call that takes no body, the body read and found empty.
async fn without_body<S>(
    s: &Routed<S>,
    path: Result<Path<String>, PathRejection>,
    head: &Parts,
    payload: Body,
) -> Result<GrantId, Fail> {
    let id = grant_id(path)?;
    expect_empty(&body(s, head, payload).await?)?;
    Ok(id)
}
