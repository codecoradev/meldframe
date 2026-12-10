//! The grant revoke endpoint: the server-to-server call Meldframe makes when a person revokes an agent's grant,
//! modelled on Gatehouse's own route (`src/routes/internal-oauth.ts` and `docs/runbook-security.md` of the Gatehouse
//! repository, read and not run).
//!
//! `POST /api/internal/oauth/grants/revoke` at the ORIGIN of the provider (not under the issuer's path), `{"user_sub",
//! "client_id"}` in, `{"revoked": true|false}` out. The caller authenticates with HTTP Basic (`client_secret_basic`,
//! both halves form-encoded) as a confidential client that the provider lists for revokes (`may_revoke_grants`, Gatehouse's
//! `OAUTH_GRANT_REVOKE_CLIENTS`). The answers are Gatehouse's: `401 {"error":"invalid_client"}` with
//! `WWW-Authenticate: Basic realm="gatehouse"` for a missing, wrong or unknown credential or a public client, `403
//! {"error":"forbidden"}` for a client that may not, `400 {"error":"invalid_request"}` for a body that is not the pair (each
//! member a non-empty string of at most 255 characters), and `200 {"revoked": bool}`. The content type is not read, as
//! Gatehouse does not read it. Two rules are the fake's and are stricter than Gatehouse's, so that a client that passes
//! them passes the real one: a body of exactly those two members, none named twice, and at most 16 KiB (`413`).
//!
//! What is revoked is the refresh tokens and the codes not yet redeemed that were issued for that person and that
//! client; an access token already written is a JWT and stays good until it expires, which is why Meldframe keeps a
//! deny of its own. `true` says something was removed; a pair with nothing to remove is `false`.

use crate::flow::basic_client;
use crate::reply::json_reply;
use crate::state::{Fault, Shared};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use serde_json::json;
use std::sync::Arc;

pub(crate) async fn revoke(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let refuse = |status, code: &str| json_reply(status, &json!({ "error": code }));
    let Some(caller) = basic_client(&s, &headers) else {
        let mut reply = refuse(StatusCode::UNAUTHORIZED, "invalid_client");
        reply.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Basic realm=\"gatehouse\""),
        );
        return reply;
    };
    if !caller.may_revoke_grants || s.lock().has(Fault::RevokeRefused) {
        return refuse(StatusCode::FORBIDDEN, "forbidden");
    }
    let Some((sub, client_id)) = pair(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let mut g = s.lock();
    let revoked = if g.has(Fault::RevokeFalse) {
        false
    } else {
        let before = g.codes.len() + g.refresh.len();
        g.codes
            .retain(|_, c| !(c.sub == sub && c.client_id == client_id));
        g.refresh
            .retain(|_, r| !(r.sub == sub && r.client_id == client_id));
        g.codes.len() + g.refresh.len() < before
    };
    drop(g);
    json_reply(StatusCode::OK, &json!({ "revoked": revoked }))
}

/// `user_sub` and `client_id` of a body that is a JSON object with those two members, each a non-empty string of at
/// most 255 bytes, and nothing else; a body that names a member twice is refused (`crate::strict`).
fn pair(body: &[u8]) -> Option<(String, String)> {
    let members = crate::strict::object(body)?;
    let text = |name: &str| {
        let value = members.get(name)?.as_str()?;
        (!value.is_empty() && value.len() <= 255).then(|| value.to_owned())
    };
    (members.len() == 2).then_some((text("user_sub")?, text("client_id")?))
}
