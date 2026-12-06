//! The code exchange: the request to the token endpoint and the reading of what it answers.
//!
//! The request is the authorization code grant with PKCE (RFC 6749 section 4.1.3, RFC 7636 section 4.5): `grant_type`,
//! `code`, `redirect_uri` (the exact registered address) and `code_verifier`, and the client proves who it is in one of
//! two ways and never both: `client_secret_basic` (the id and the secret each form-encoded, then joined by a colon and
//! base64, RFC 6749 section 2.3.1) or, when the provider does not take that, `client_secret_post`. No `client_id` goes
//! in the body of a basic request, and no `resource`: the web sign-in asks for none, so its access token is opaque and
//! is dropped.
//!
//! What is read from the answer, and what is not:
//!
//! - `200`: a JSON object (the strict reader) with an `access_token` that is a string (it must be there, and it is
//!   never kept), a `token_type` of `Bearer` (any case) and an `id_token`, which is returned and is the only thing
//!   that leaves this module. `refresh_token`, `expires_in`, `scope` and every other member are ignored: the web session
//!   asks for no `offline_access` and keeps no token of the provider (ADR-0022), so there is nothing to refresh.
//! - `4xx` with a JSON object that has an `error` string: the provider's refusal, as one of the words of
//!   [`Refusal`]. Its `error_description` and every other member are dropped.
//! - `429`, and a `4xx` whose `error` is `server_error` or `temporarily_unavailable`: the provider failed or asked for
//!   time, which is an outage.
//! - anything else (`5xx`, a status that is not `200` and has no OAuth error, a body that is not JSON): the provider
//!   gave no usable answer, which is an outage.

use crate::error::{Cause, ExchangeProblem, OidcError, Refusal};
use crate::fetch::Reply;
use crate::settings::{Secret, Settings};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use meldframe_oidc::Verifier;
use serde_json::Value;

use crate::discovery::ClientAuth;

/// The most bytes of an authorization code (ADR-0022, Bounds on every input: `state` and `code` 512 bytes).
pub const MAX_CODE: usize = 512;

const JSON: &[&str] = &["application/json"];

/// A request for the token endpoint: the optional `Authorization` header value and the form body.
pub(crate) struct Request {
    pub authorization: Option<String>,
    pub body: String,
}

/// An authorization code the provider could have issued: 1 to 512 bytes of visible ASCII (RFC 6749 appendix A.11).
pub(crate) fn plain_code(code: &str) -> bool {
    !code.is_empty() && code.len() <= MAX_CODE && code.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

pub(crate) fn request(
    settings: &Settings,
    auth: ClientAuth,
    code: &str,
    verifier: &Verifier,
) -> Request {
    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", &settings.redirect_uri),
        ("code_verifier", verifier.expose()),
    ];
    let authorization = match auth {
        ClientAuth::Basic => Some(basic(&settings.client_id, &settings.secret)),
        ClientAuth::Post => {
            form.push(("client_id", &settings.client_id));
            form.push(("client_secret", settings.secret.expose()));
            None
        }
    };
    Request {
        authorization,
        body: serde_urlencoded::to_string(&form).expect("text pairs are a form"),
    }
}

/// The `Authorization` header value of `client_secret_basic`: `Basic` and the base64 of `id:secret`, each of the two
/// encoded as a form value first, so that a colon, a space or a percent sign in either is not read as a separator.
pub(crate) fn basic(client_id: &str, secret: &Secret) -> String {
    let encoded = |value: &str| {
        let pair = serde_urlencoded::to_string([("v", value)]).expect("text is a form");
        pair["v=".len()..].to_owned()
    };
    let credentials = format!("{}:{}", encoded(client_id), encoded(secret.expose()));
    format!("Basic {}", STANDARD.encode(credentials))
}

/// The ID token of an answer, or why there is none.
pub(crate) fn read(reply: &Reply) -> Result<String, OidcError> {
    match reply.status {
        200 => {
            let object = reply.object(JSON).map_err(OidcError::Unavailable)?;
            if !matches!(object.get("access_token"), Some(Value::String(t)) if !t.is_empty()) {
                return Err(exchange(ExchangeProblem::NoAccessToken));
            }
            let bearer = matches!(object.get("token_type"),
                Some(Value::String(t)) if t.eq_ignore_ascii_case("bearer"));
            if !bearer {
                return Err(exchange(ExchangeProblem::TokenType));
            }
            match object.get("id_token") {
                Some(Value::String(token)) if !token.is_empty() => Ok(token.clone()),
                _ => Err(exchange(ExchangeProblem::NoIdToken)),
            }
        }
        // Too many requests is the provider asking to be left alone for a while: an outage, not a refused code.
        429 => Err(OidcError::Unavailable(Cause::Server)),
        400..=499 => {
            let object = reply.object(JSON).map_err(OidcError::Unavailable)?;
            match object.get("error") {
                // The two words of RFC 6749 that say the provider failed, not the request.
                Some(Value::String(error))
                    if matches!(error.as_str(), "server_error" | "temporarily_unavailable") =>
                {
                    Err(OidcError::Unavailable(Cause::Server))
                }
                Some(Value::String(error)) => {
                    Err(exchange(ExchangeProblem::Refused(Refusal::of(error))))
                }
                _ => Err(OidcError::Unavailable(Cause::Status)),
            }
        }
        500..=599 => Err(OidcError::Unavailable(Cause::Server)),
        _ => Err(OidcError::Unavailable(Cause::Status)),
    }
}

fn exchange(problem: ExchangeProblem) -> OidcError {
    OidcError::Exchange(problem)
}
