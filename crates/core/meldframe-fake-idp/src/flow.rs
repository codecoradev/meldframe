//! `/authorize` and `/token`: the authorization code flow with PKCE S256 that Meldframe runs, and the refresh grant.
//!
//! A strict provider: a repeated parameter is refused, the redirect address is compared as a string and a bad one is
//! never redirected to, PKCE is required of every client, a code is used once (whatever the outcome of its first use),
//! a refresh token is used once and replaced. Errors go to the redirect address as `error=` once it is known to be good,
//! and as a plain `400` before that.

use crate::reply::json_reply;
use crate::state::{Client, Code, Fault, Refresh, Shared, SignIn};
use crate::tokens::WRONG_ISSUER;
use axum::body::{Body, Bytes};
use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// How long a code lives, in seconds.
const CODE_LIFE: u64 = 60;
const MAX_PARAMS: usize = 8 * 1024;
const MAX_SCOPES: usize = 16;

pub(crate) type Params = HashMap<String, String>;

/// The parameters of a query or a form, each once.
pub(crate) fn parse(text: &str) -> Option<Params> {
    if text.len() > MAX_PARAMS {
        return None;
    }
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(text).ok()?;
    let mut out = Params::new();
    for (name, value) in pairs {
        if out.insert(name, value).is_some() {
            return None;
        }
    }
    Some(out)
}

pub(crate) async fn authorize(State(s): State<Arc<Shared>>, RawQuery(query): RawQuery) -> Response {
    let Some(p) = parse(query.as_deref().unwrap_or("")) else {
        return plain_error("the request is not a good query");
    };
    let Some(client) = p.get("client_id").and_then(|id| s.client(id)) else {
        return plain_error("unknown client");
    };
    let Some(redirect) = p
        .get("redirect_uri")
        .filter(|uri| client.redirect_uris.contains(uri))
    else {
        return plain_error("the redirect address is not registered");
    };
    let state = p.get("state").map(String::as_str);
    let fail = |code: &str| redirect_to(&s, redirect, &[("error", code)], state);
    if p.get("response_type").map(String::as_str) != Some("code") {
        return fail("unsupported_response_type");
    }
    let challenge = p
        .get("code_challenge")
        .filter(|c| shaped_like_a_challenge(c));
    let (Some(challenge), Some("S256")) = (
        challenge,
        p.get("code_challenge_method").map(String::as_str),
    ) else {
        return fail("invalid_request");
    };
    let Some(scope) =
        words(p.get("scope").map_or("", String::as_str)).filter(|w| w.iter().all(|w| s.serves(w)))
    else {
        return fail("invalid_scope");
    };
    let resource = p.get("resource").cloned();
    if resource.as_deref().is_some_and(|r| !a_resource(r)) {
        return fail("invalid_target");
    }
    let code = {
        let mut g = s.lock();
        let Some(person) = g.person.clone() else {
            drop(g);
            return fail("access_denied");
        };
        let code = g.random("code-");
        let sid = g.random("sid-");
        let made = Code {
            client_id: client.id.clone(),
            redirect_uri: redirect.clone(),
            challenge: challenge.clone(),
            scope,
            nonce: p.get("nonce").cloned(),
            resource,
            sub: person.sub.clone(),
            sid,
            made_at: s.now(),
        };
        g.codes.insert(code.clone(), made);
        code
    };
    redirect_to(&s, redirect, &[("code", &code)], state)
}

fn iss_of(s: &Shared) -> String {
    match s.lock().has(Fault::WrongIssuer) {
        true => WRONG_ISSUER.to_owned(),
        false => s.issuer.clone(),
    }
}

/// A `302` to `redirect` with `parameters`, the `state` of the request echoed as it came and the `iss` of the
/// response (RFC 9207), which the wrong-issuer switch changes.
fn redirect_to(
    s: &Shared,
    redirect: &str,
    parameters: &[(&str, &str)],
    state: Option<&str>,
) -> Response {
    let issuer = iss_of(s);
    let mut all: Vec<(&str, &str)> = parameters.to_vec();
    if let Some(state) = state {
        all.push(("state", state));
    }
    all.push(("iss", &issuer));
    found(redirect, &all)
}

/// A `302` to `redirect` with `parameters` added to its query.
pub(crate) fn found(redirect: &str, parameters: &[(&str, &str)]) -> Response {
    let sep = if redirect.contains('?') { '&' } else { '?' };
    let location = format!(
        "{redirect}{sep}{}",
        serde_urlencoded::to_string(parameters).unwrap_or_default()
    );
    let headers = [
        (header::LOCATION, location.as_str()),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (StatusCode::FOUND, headers, Body::empty()).into_response()
}

pub(crate) fn plain_error(text: &'static str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        [(header::CACHE_CONTROL, "no-store")],
        text,
    )
        .into_response()
}

/// A scope text as words: at least one and at most 16, no empty word.
fn words(text: &str) -> Option<Vec<String>> {
    let w: Vec<String> = text.split(' ').map(str::to_owned).collect();
    (!text.is_empty() && w.len() <= MAX_SCOPES && w.iter().all(|w| !w.is_empty())).then_some(w)
}

fn shaped_like_a_challenge(c: &str) -> bool {
    c.len() == 43
        && c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// An absolute `http` or `https` address with no fragment (RFC 8707).
fn a_resource(r: &str) -> bool {
    (r.starts_with("https://") || r.starts_with("http://"))
        && !r.contains('#')
        && r.len() <= 2048
        && r.is_ascii()
}

pub(crate) async fn token(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(p) = media_is(&headers, "application/x-www-form-urlencoded")
        .then_some(&body)
        .and_then(|b| std::str::from_utf8(b).ok())
        .and_then(parse)
    else {
        return refuse(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(client) = authenticate(&s, &headers, &p) else {
        return refuse(StatusCode::UNAUTHORIZED, "invalid_client");
    };
    match p.get("grant_type").map(String::as_str) {
        Some("authorization_code") => code_grant(&s, client, &p),
        Some("refresh_token") => refresh_grant(&s, client, &p),
        _ => refuse(StatusCode::BAD_REQUEST, "unsupported_grant_type"),
    }
}

/// Whether the request has one `Content-Type` and its media type is `want` (`type/subtype`). The media type is compared
/// without regard to case and the parameters after `;` are ignored, but nothing else may stand in front of it or behind
/// it, so `application/x-www-form-urlencodedx` and `text/plain; application/x-www-form-urlencoded` are not the form.
/// Two headers are two answers and are refused.
pub(crate) fn media_is(headers: &HeaderMap, want: &str) -> bool {
    let mut all = headers.get_all(header::CONTENT_TYPE).iter();
    match (all.next(), all.next()) {
        (Some(value), None) => value
            .to_str()
            .ok()
            .and_then(|v| v.split(';').next())
            .is_some_and(|t| t.trim().eq_ignore_ascii_case(want)),
        _ => false,
    }
}

fn refuse(status: StatusCode, code: &str) -> Response {
    json_reply(status, &json!({ "error": code }))
}

/// The client of a `client_secret_basic` header with the right secret. A public client has no secret, so none is
/// found for it. `None` too for a header that is not well formed.
pub(crate) fn basic_client<'a>(s: &'a Shared, headers: &HeaderMap) -> Option<&'a Client> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(value.strip_prefix("Basic ")?)
        .ok()?;
    let (id, secret) = std::str::from_utf8(&decoded).ok()?.split_once(':')?;
    // RFC 6749 section 2.3.1: each half is form-encoded before the base64, as Gatehouse reads it.
    let (id, secret) = (form_decode(id)?, form_decode(secret)?);
    let client = s.client(&id)?;
    (client.secret.as_deref() == Some(secret.as_str())).then_some(client)
}

/// One half of a Basic credential, form-decoded (`+` is a space, `%XX` a byte); `None` for text that is not valid.
fn form_decode(half: &str) -> Option<String> {
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(&format!("v={half}")).ok()?;
    match pairs.as_slice() {
        [(name, value)] if name == "v" => Some(value.clone()),
        _ => None,
    }
}

/// The client a token request is from: `client_secret_basic`, `client_secret_post` or none (a public client).
fn authenticate<'a>(s: &'a Shared, headers: &HeaderMap, p: &Params) -> Option<&'a Client> {
    if headers.contains_key(header::AUTHORIZATION) {
        // A credential in two places is refused (RFC 6749 section 2.3).
        return basic_client(s, headers).filter(|_| !p.contains_key("client_secret"));
    }
    let client = s.client(p.get("client_id")?)?;
    (client.secret.as_ref() == p.get("client_secret")).then_some(client)
}

fn code_grant(s: &Shared, client: &Client, p: &Params) -> Response {
    let bad = |c: &str| refuse(StatusCode::BAD_REQUEST, c);
    let Some(code) = p.get("code").and_then(|c| s.lock().codes.remove(c)) else {
        return bad("invalid_grant");
    };
    let verified = p
        .get("code_verifier")
        .and_then(|v| meldframe_oidc::Verifier::parse(v).ok());
    let good = code.client_id == client.id
        && p.get("redirect_uri") == Some(&code.redirect_uri)
        && s.now().saturating_sub(code.made_at) <= CODE_LIFE
        && verified.is_some_and(|v| v.challenge() == code.challenge);
    if !good {
        return bad("invalid_grant");
    }
    if p.get("resource")
        .is_some_and(|r| Some(r) != code.resource.as_ref())
    {
        return bad("invalid_target");
    }
    let id_token = code.scope.iter().any(|w| w == "openid").then(|| {
        let name = code
            .scope
            .iter()
            .any(|w| w == "profile")
            .then(|| s.lock().person.as_ref().map(|p| p.name.clone()))
            .flatten();
        s.id_token(
            &client.id,
            &code.sub,
            &code.sid,
            code.nonce.as_deref(),
            name.as_deref(),
        )
    });
    s.lock().signins.push(SignIn {
        sid: code.sid.clone(),
        sub: code.sub.clone(),
        client_id: client.id.clone(),
    });
    let grant = Refresh {
        client_id: client.id.clone(),
        sub: code.sub,
        sid: code.sid,
        scope: code.scope,
        resource: code.resource,
    };
    answer(s, grant, id_token)
}

fn refresh_grant(s: &Shared, client: &Client, p: &Params) -> Response {
    let bad = |c: &str| refuse(StatusCode::BAD_REQUEST, c);
    // Used once: the old token is gone whether or not the request is good.
    let Some(mut grant) = p
        .get("refresh_token")
        .and_then(|t| s.lock().refresh.remove(t))
    else {
        return bad("invalid_grant");
    };
    if grant.client_id != client.id {
        return bad("invalid_grant");
    }
    if let Some(narrower) = p.get("scope") {
        match words(narrower).filter(|w| w.iter().all(|w| grant.scope.contains(w))) {
            Some(w) => grant.scope = w,
            None => return bad("invalid_scope"),
        }
    }
    answer(s, grant, None)
}

/// The token response of a grant: an access token (a JWT for a resource, else opaque), a refresh token when
/// `offline_access` is in the scope, and the ID token it is given.
fn answer(s: &Shared, grant: Refresh, id_token: Option<String>) -> Response {
    let access = match &grant.resource {
        Some(r) => s.access_token(&grant.client_id, &grant.sub, &grant.sid, &grant.scope, r),
        None => s.lock().random("opaque-"),
    };
    let mut body = json!({"access_token": access, "token_type": "Bearer", "expires_in": s.settings.token_ttl,
                          "scope": grant.scope.join(" ")});
    if let Some(id_token) = id_token {
        body["id_token"] = Value::String(id_token);
    }
    if grant.scope.iter().any(|w| w == "offline_access") {
        let mut g = s.lock();
        let refresh = g.random("refresh-");
        body["refresh_token"] = Value::String(refresh.clone());
        g.refresh.insert(refresh, grant);
    }
    let mut reply = json_reply(StatusCode::OK, &body);
    reply
        .headers_mut()
        .insert(header::PRAGMA, "no-cache".parse().expect("a header value"));
    reply
}
