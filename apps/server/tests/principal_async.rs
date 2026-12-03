//! `Shared::principal_async` (ADR-0022, slice 2a) answers exactly what `Shared::principal` answers, for a good
//! token, no token, a wrong one, a kind the server does not accept, a build that is too old and a spent budget,
//! because the routes move to it one at a time (slice 2b) and no route may change its answer on the way. What a
//! caller sees is the status, the headers that carry meaning (`WWW-Authenticate`, `Retry-After`) and the body.

mod http_common;

use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::IntoResponse;
use futures_util::FutureExt;
use http_common::{Fake, TOKEN, config, tokens};
use meldframe_host::{AcceptedKinds, MinVersions, Principal};
use meldframe_http::{CLIENT_VERSION_HEADER, Config, Rate, Reply, Shared, shared};
use std::sync::Arc;

fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut h = HeaderMap::new();
    for (name, value) in pairs {
        h.append(
            axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_str(value).unwrap(),
        );
    }
    h
}

fn bearer(token: &str) -> HeaderMap {
    headers(&[(header::AUTHORIZATION.as_str(), &format!("Bearer {token}"))])
}

fn state(config: Config) -> Arc<Shared> {
    shared(tokens(), Fake::ok(), config)
}

/// What a caller sees of a refusal.
#[derive(Debug, PartialEq)]
struct Seen {
    status: u16,
    challenge: Option<String>,
    retry_after: Option<String>,
    body: serde_json::Value,
}

fn seen(r: Reply) -> Seen {
    let r = r.into_response();
    let head = |name| {
        r.headers()
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
    };
    let (status, challenge, retry_after) = (
        r.status().as_u16(),
        head(header::WWW_AUTHENTICATE),
        head(header::RETRY_AFTER),
    );
    let body = axum::body::to_bytes(r.into_body(), 1 << 16)
        .now_or_never()
        .unwrap()
        .unwrap();
    Seen {
        status,
        challenge,
        retry_after,
        body: serde_json::from_slice(&body).unwrap(),
    }
}

type Answer = Result<String, Seen>;

fn who(r: Result<Principal, Reply>) -> Answer {
    r.map(|p| format!("{}/{}", p.workspace, p.actor))
        .map_err(seen)
}

/// Both seams on the same request, against two fresh states so neither spends the other's budget.
fn both(config: impl Fn() -> Config, h: &HeaderMap) -> (Answer, Answer) {
    let old = who(state(config()).principal(h));
    let new = who(state(config()).principal_async(h).now_or_never().unwrap());
    (old, new)
}

#[test]
fn a_good_token_gives_the_same_principal() {
    let (old, new) = both(config, &bearer(TOKEN));
    assert_eq!(old, Ok("ws_1/agent:alpha".into()));
    assert_eq!(new, old);
}

#[test]
fn a_missing_a_wrong_and_a_repeated_credential_are_refused_alike() {
    let auth = header::AUTHORIZATION.as_str();
    let cases = [
        HeaderMap::new(),
        bearer("dev-token-alpha-0"),
        headers(&[(auth, "Basic dev-token-alpha-1")]),
        headers(&[(auth, "Bearer"), (auth, "Bearer dev-token-alpha-1")]),
        headers(&[
            (auth, "Bearer dev-token-alpha-1"),
            (auth, "Bearer dev-token-alpha-1"),
        ]),
    ];
    for h in cases {
        let (old, new) = both(config, &h);
        let refused = old.as_ref().unwrap_err();
        assert_eq!(refused.status, 401, "{h:?}");
        assert_eq!(refused.challenge.as_deref(), Some("Bearer"), "{h:?}");
        assert_eq!(new, old, "{h:?}");
    }
}

#[test]
fn a_kind_the_server_does_not_accept_is_refused_alike() {
    let only_web = || Config {
        client_kinds: AcceptedKinds::parse("web").unwrap(),
        ..config()
    };
    let (old, new) = both(only_web, &bearer(TOKEN));
    let refused = old.as_ref().unwrap_err();
    assert_eq!(refused.status, 403);
    assert_eq!(refused.body["error"]["code"], "client_kind_refused");
    assert_eq!(new, old);
}

#[test]
fn a_build_that_is_too_old_is_refused_alike() {
    let agents_from_1 = || Config {
        min_client_versions: MinVersions::parse("agent=1.0.0").unwrap(),
        ..config()
    };
    let auth = header::AUTHORIZATION.as_str();
    let with = |version: &str| {
        headers(&[
            (auth, &format!("Bearer {TOKEN}")),
            (CLIENT_VERSION_HEADER, version),
        ])
    };
    // No version, an old one and one that is not a version are refused; the minimum itself passes.
    for h in [bearer(TOKEN), with("0.9.9"), with("one")] {
        let (old, new) = both(agents_from_1, &h);
        let refused = old.as_ref().unwrap_err();
        assert_eq!(refused.status, 403, "{h:?}");
        assert_eq!(refused.body["error"]["code"], "client_too_old", "{h:?}");
        assert_eq!(new, old, "{h:?}");
    }
    let (old, new) = both(agents_from_1, &with("1.0.0"));
    assert_eq!(old, Ok("ws_1/agent:alpha".into()));
    assert_eq!(new, old);
}

#[test]
fn it_spends_one_call_of_the_budget_like_principal_does() {
    let one = || Config {
        per_principal: Rate {
            burst: 1,
            per_second: 1,
        },
        ..config()
    };
    let h = bearer(TOKEN);
    let (sync, asynch) = (state(one()), state(one()));
    assert!(sync.principal(&h).is_ok());
    assert!(asynch.principal_async(&h).now_or_never().unwrap().is_ok());
    let old = seen(sync.principal(&h).unwrap_err());
    let new = seen(
        asynch
            .principal_async(&h)
            .now_or_never()
            .unwrap()
            .unwrap_err(),
    );
    assert_eq!(old.status, 429);
    assert_eq!(old.body["error"]["code"], "rate_limited");
    assert!(old.retry_after.is_some());
    assert_eq!(new, old);
}

/// The route handlers await it on tasks that move between threads.
#[test]
fn the_future_of_principal_async_is_send() {
    fn is_send<T: Send>(_: &T) {}
    let h = bearer(TOKEN);
    let s = state(config());
    is_send(&s.principal_async(&h));
}
