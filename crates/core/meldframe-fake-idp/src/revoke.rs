//! The grant revoke endpoint: the server-to-server call Meldframe makes when a person revokes an agent's grant
//! (ADR-0022).
//!
//! `{"user_sub", "client_id"}` in, `{"revoked": true|false}` out. That much is the ADR's. Everything else here is the fake's invention, which the ADR does not know and M2 S0 must confirm: the path, the authentication of
//! the caller (`client_secret_basic` by a client with the `may_revoke_grants` flag, `401` for any other, `403` for a
//! client that may not), a body of exactly those two members (`400` for anything else, `415` for another content
//! type, `413` over 16 KiB) and what `false` means (nothing was removed).
//!
//! What is revoked is the refresh tokens and the codes not yet redeemed that were issued for that person and that
//! client; an access token already written is a JWT and stays good until it expires, which is why Meldframe keeps a
//! deny of its own. `true` says something was removed; a pair with nothing to remove is `false`.

use crate::flow::{basic_client, media_is};
use crate::reply::json_reply;
use crate::state::{Fault, Shared};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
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
        return refuse(StatusCode::UNAUTHORIZED, "invalid_client");
    };
    if !caller.may_revoke_grants || s.lock().has(Fault::RevokeRefused) {
        return refuse(StatusCode::FORBIDDEN, "access_denied");
    }
    if !media_is(&headers, "application/json") {
        return refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, "invalid_request");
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
/// most 2,048 bytes, and nothing else; a body that names a member twice is refused (`crate::strict`).
fn pair(body: &[u8]) -> Option<(String, String)> {
    let members = crate::strict::object(body)?;
    let text = |name: &str| {
        let value = members.get(name)?.as_str()?;
        (!value.is_empty() && value.len() <= 2048).then(|| value.to_owned())
    };
    (members.len() == 2).then_some((text("user_sub")?, text("client_id")?))
}
