//! The server-to-server revoke of a person's grant for one client at the identity provider (ADR-0022, slice 16b).
//!
//! `POST <issuer>/grants/revoke` with `{"user_sub", "client_id"}`, authenticated as the confidential client of the web
//! sign-in (`client_secret_basic`), answered `{"revoked": true|false}`. The body shape is the ADR's. **The path, the
//! authentication and every status are the fake provider's own invention** (`crates/core/meldframe-fake-idp`), which M2 S0
//! must confirm against the real Gatehouse, and so is what `false` means: the ADR does not assume it, because the call is
//! idempotent and `false` cannot be told from a failure. This module reads `false` as what it is, an answer that is not a
//! confirmation, and leaves the policy to the caller.
//!
//! It has the limits of every call of this client (`fetch.rs`: loopback http, no redirect, 5 seconds for the whole
//! exchange, 64 KiB, JSON only), and its failures are [`OidcError`]s with stable codes that repeat nothing the provider
//! said: an outage, a `429` and an OAuth `server_error` are `unavailable`; a `401`, a `403` and any other refusal, and a
//! `200` that is no answer, are [`RevokeProblem`]s.
//!
//! - `200` with `revoked: true`: the refresh tokens of the pair are gone (the one answer that confirms).
//! - `200` with `revoked: false`: nothing was removed, which may mean it was done already.
//! - everything else is an error, and none of it confirms.

use crate::client::OidcClient;
use crate::error::{Cause, OidcError, RevokeProblem};
use crate::exchange::basic;
use crate::fetch::Reply;
use meldframe_identity::MAX_SUBJECT;
use meldframe_oidc::plain_client_id;
use serde_json::Value;

const JSON: &[&str] = &["application/json"];

impl OidcClient {
    /// Asks the provider to revoke the refresh tokens that `client_id` holds for the person `user_sub`: `Ok(true)` when
    /// it says it did, `Ok(false)` when it says it removed nothing, an error when it did not answer or refused.
    ///
    /// The subject and the client id are held to the rules of an issued one (a subject of 1 to 255 bytes with no control
    /// or hidden character, a client id of visible ASCII of at most 2,048 bytes) before any call, and the client's own id
    /// and secret are the credential. One request is sent and never a second: the caller's schedule decides when to ask
    /// again. Nothing the provider says is kept.
    pub async fn revoke_grant(&self, user_sub: &str, client_id: &str) -> Result<bool, OidcError> {
        let sound = meldframe_text::plain(user_sub, MAX_SUBJECT, MAX_SUBJECT).is_ok()
            && plain_client_id(client_id);
        if !sound {
            return Err(OidcError::Revoke(RevokeProblem::InputInvalid));
        }
        let this = &self.0;
        let body = serde_json::json!({"user_sub": user_sub, "client_id": client_id}).to_string();
        let credential = basic(&this.settings.client_id, &this.settings.secret);
        let reply = this
            .fetcher
            .post_json(&this.revoke_target, Some(credential), body)
            .await
            .map_err(OidcError::Unavailable)?;
        read(&reply)
    }
}

fn read(reply: &Reply) -> Result<bool, OidcError> {
    match reply.status {
        200 => {
            let object = reply.object(JSON).map_err(OidcError::Unavailable)?;
            match object.get("revoked") {
                Some(Value::Bool(revoked)) => Ok(*revoked),
                _ => Err(OidcError::Revoke(RevokeProblem::NoAnswer)),
            }
        }
        // Too many requests is the provider asking for time: an outage, not a refusal.
        429 => Err(OidcError::Unavailable(Cause::Server)),
        400..=499 => Err(refusal(reply)),
        500..=599 => Err(OidcError::Unavailable(Cause::Server)),
        _ => Err(OidcError::Unavailable(Cause::Status)),
    }
}

/// A `4xx`: an outage when the body says the provider failed (the two words of RFC 6749 for it), else a refusal by its
/// status. A body that is not an object says nothing, and the status decides.
fn refusal(reply: &Reply) -> OidcError {
    let failed = reply.object(JSON).is_ok_and(|o| {
        matches!(o.get("error"), Some(Value::String(e))
            if matches!(e.as_str(), "server_error" | "temporarily_unavailable"))
    });
    if failed {
        return OidcError::Unavailable(Cause::Server);
    }
    OidcError::Revoke(match reply.status {
        401 => RevokeProblem::Unauthorized,
        403 => RevokeProblem::Forbidden,
        _ => RevokeProblem::Refused,
    })
}
