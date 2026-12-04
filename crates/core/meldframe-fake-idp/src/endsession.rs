//! `/end-session` (RP-initiated logout) and the back-channel logout token it delivers to the relying parties whose
//! sign-ins it ends.
//!
//! The fake's choices where the ADR is silent: `client_id` is required; an `id_token_hint` is optional, and when it is
//! given it must be a JWT for that client with a `sid`, and only that sign-in ends (its signature is not checked: the
//! fake wrote it, and the hint only says which sign-in); with no hint every sign-in of the scripted person ends. A
//! request that is refused ends nothing. Refresh tokens are left alone, so signing out of the provider ends no agent
//! grant, which is the ADR's working default. A delivery that fails does not fail the sign-out.

use crate::client::request;
use crate::flow::{Params, found, parse, plain_error};
use crate::state::{Delivery, Shared, SignIn};
use axum::body::Body;
use axum::extract::{RawQuery, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// How long a delivery may take, whole.
const DELIVERY_TIME: Duration = Duration::from_secs(3);

pub(crate) async fn end_session(
    State(s): State<Arc<Shared>>,
    RawQuery(query): RawQuery,
) -> Response {
    let Some(p) = parse(query.as_deref().unwrap_or("")) else {
        return plain_error("the request is not a good query");
    };
    let Some(client) = p.get("client_id").and_then(|id| s.client(id)) else {
        return plain_error("unknown client");
    };
    let redirect = match p.get("post_logout_redirect_uri") {
        None => None,
        Some(uri) if client.post_logout_redirect_uris.contains(uri) => Some(uri),
        Some(_) => return plain_error("the post-logout redirect address is not registered"),
    };
    let hinted = match hint_sid(&p, &client.id) {
        Ok(sid) => sid,
        Err(text) => return plain_error(text),
    };
    let ended: Vec<SignIn> = {
        let mut g = s.lock();
        let sub = g.person.as_ref().map(|person| person.sub.clone());
        let (ended, kept) = std::mem::take(&mut g.signins)
            .into_iter()
            .partition(|sign_in| match &hinted {
                Some(sid) => sign_in.sid == *sid,
                None => Some(&sign_in.sub) == sub.as_ref(),
            });
        g.signins = kept;
        ended
    };
    for sign_in in &ended {
        deliver(
            &s,
            &sign_in.client_id,
            Some(&sign_in.sub),
            Some(&sign_in.sid),
        )
        .await;
    }
    match redirect {
        Some(uri) => found(
            uri,
            &p.get("state")
                .map_or(vec![], |v| vec![("state", v.as_str())]),
        ),
        None => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "no-store")],
            Body::from("signed out"),
        )
            .into_response(),
    }
}

/// The `sid` of the `id_token_hint`, which must be an ID token for `client_id`; `None` when there is no hint.
fn hint_sid(p: &Params, client_id: &str) -> Result<Option<String>, &'static str> {
    let Some(hint) = p.get("id_token_hint") else {
        return Ok(None);
    };
    let bad = "the id_token_hint is not an ID token for this client";
    let parts: Vec<&str> = hint.split('.').collect();
    let [_, payload, _] = parts[..] else {
        return Err(bad);
    };
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| bad)?;
    let claims = crate::strict::object(&decoded).ok_or(bad)?;
    match (
        claims.get("aud").and_then(Value::as_str),
        claims.get("sid").and_then(Value::as_str),
    ) {
        (Some(aud), Some(sid)) if aud == client_id && !sid.is_empty() => Ok(Some(sid.to_owned())),
        _ => Err(bad),
    }
}

/// Posts a logout token for `sub` and `sid` to the back-channel address of `client_id`, and records how it went.
/// `None` when nothing was tried: no such client, no address, or neither `sub` nor `sid`.
pub(crate) async fn deliver(
    s: &Shared,
    client_id: &str,
    sub: Option<&str>,
    sid: Option<&str>,
) -> Option<Delivery> {
    let uri = s.client(client_id)?.backchannel_logout_uri.clone()?;
    if sub.is_none() && sid.is_none() {
        return None;
    }
    let token = s.logout_token(client_id, sub, sid);
    let body = serde_urlencoded::to_string([("logout_token", token)]).unwrap_or_default();
    let headers = [("Content-Type", "application/x-www-form-urlencoded")];
    let sent = request("POST", &uri, &headers, body.as_bytes(), DELIVERY_TIME).await;
    let delivery = Delivery {
        client_id: client_id.to_owned(),
        sid: sid.map(str::to_owned),
        status: sent.ok().map(|reply| reply.status),
    };
    s.lock().deliveries.push(delivery.clone());
    Some(delivery)
}
