//! The satellite routes wait for the authenticator (ADR-0022, slice 2c), as REST, `/v1/ws` and `/mcp` do (slice 2b):
//! the file snapshot, the live socket, the asset routes, the capture upload, the activity list and the review
//! setter, and the checkpoint list, create and state routes. An authenticator that cannot answer is 503
//! `unavailable` on each (retryable, no challenge, no reason in the body); one that answers after a turn of the
//! executor is a good caller on each; one that never answers is 503 `unavailable` within the call's time limit; and
//! what a route charges the principal's budget for a call is one call, as before, after the per-address bucket.

mod http_common;

use assets::MemoryBlobs;
use axum::{Router, body::Body, http::Request, response::Response};
use capture::Config as RelayConfig;
use checkpoint_store::MemoryCheckpoints;
use http_common::{Flaky, Later, Silent, TOKEN, config, json, quick, within};
use meldframe_http::checkpoints::Gate;
use meldframe_http::live::LiveConfig;
use meldframe_http::{
    AsyncAuthenticator, CLIENT_VERSION_HEADER, Config, Rate, shared as shared_state,
};
use meldframe_server::{Server, SharedServer};
use std::sync::Arc;
use tower::ServiceExt;

/// What a route needs to be asked: its name for a failure message, the verb, the path, and the headers it
/// insists on besides the token.
struct Route {
    name: &'static str,
    method: &'static str,
    path: &'static str,
    extra: &'static [(&'static str, &'static str)],
    body: &'static str,
    /// The status and the code a known caller gets from it on a server that holds nothing.
    reached: (u16, &'static str),
}

const JSON: &[(&str, &str)] = &[("content-type", "application/json")];

const ROUTES: &[Route] = &[
    Route {
        name: "snapshot",
        method: "GET",
        path: "/v1/files/f",
        extra: &[],
        body: "",
        reached: (404, "not_found"),
    },
    Route {
        name: "live",
        method: "GET",
        path: "/v1/live/f",
        extra: &[],
        body: "",
        // The test has no connection to take over: a request that is no upgrade is refused as one, after the caller was let in.
        reached: (400, "bad_request"),
    },
    Route {
        name: "assets list",
        method: "GET",
        path: "/v1/assets",
        extra: &[],
        body: "",
        reached: (200, ""),
    },
    Route {
        name: "assets download",
        method: "GET",
        path: "/v1/assets/0000000000000000000000000000000000000000000000000000000000000000",
        extra: &[],
        body: "",
        reached: (404, "asset_not_found"),
    },
    Route {
        name: "assets upload",
        method: "POST",
        path: "/v1/assets",
        extra: &[],
        body: "not an image",
        reached: (415, "asset_type_refused"),
    },
    Route {
        name: "capture upload",
        method: "POST",
        path: "/captures/r1",
        extra: &[],
        body: "",
        reached: (400, "bad_request"),
    },
    Route {
        name: "activity list",
        method: "GET",
        path: "/v1/files/f/batches",
        extra: &[],
        body: "",
        reached: (200, ""),
    },
    Route {
        name: "activity review",
        method: "PUT",
        path: "/v1/files/f/batches/1/review",
        extra: JSON,
        body: r#"{"state":"accepted"}"#,
        // Nobody is a reviewer on this server.
        reached: (403, "forbidden"),
    },
    Route {
        name: "checkpoints list",
        method: "GET",
        path: "/v1/files/f/checkpoints",
        extra: &[],
        body: "",
        reached: (200, ""),
    },
    Route {
        name: "checkpoints create",
        method: "POST",
        path: "/v1/files/f/checkpoints",
        extra: JSON,
        body: r#"{"label":"x"}"#,
        reached: (403, "forbidden"),
    },
    Route {
        name: "checkpoints state",
        method: "GET",
        path: "/v1/files/f/checkpoints/1/state",
        extra: &[],
        body: "",
        reached: (403, "forbidden"),
    },
];

/// Every satellite route over one state, in memory, with `auth` as the authenticator.
fn app(auth: Arc<dyn AsyncAuthenticator>, config: Config) -> Router {
    let server = Arc::new(SharedServer::new(Server::assemble()));
    let clock = config.clock.clone();
    let state = shared_state(auth, server.clone(), config);
    let relay = RelayConfig {
        max_bytes: 4096,
        max_pixels: 1_000_000,
        timeout_ms: 10_000,
        max_pending: 16,
        max_pending_per_client: 4,
        max_clients: 16,
        max_pending_per_workspace: 8,
        max_pending_per_principal: 4,
        max_clients_per_workspace: 8,
    };
    let cap = meldframe_http::capture::Capture::new(
        state.clone(),
        server.clone(),
        server.clone(),
        clock.clone(),
        relay,
        meldframe_http::capture::Options::default(),
    );
    let (live, _timer) =
        meldframe_http::live::routes(state.clone(), server.clone(), LiveConfig::default(), clock);
    let assets = meldframe_http::assets::routes(state.clone(), Arc::new(MemoryBlobs::default()));
    let activity = meldframe_http::activity::Activity::new(
        Arc::new(activity_store::MemoryBatches::default()),
        server.clone(),
    )
    .routes(state.clone());
    let gate = Gate {
        may: Arc::new(|_| false),
        policy: Some(meldframe_module::Policy::Auto),
        state_policy: Some(meldframe_module::Policy::Auto),
        publish: Arc::new(|_, _, _| 0),
        past: server.clone(),
    };
    let checkpoints = meldframe_http::checkpoints::install(
        &state,
        Arc::new(MemoryCheckpoints::default()),
        server.clone(),
        gate,
    );
    live.merge(meldframe_http::snapshot::routes(state, server))
        .merge(assets)
        .merge(cap.routes())
        .merge(activity)
        .merge(checkpoints)
}

fn ask(r: &Route, authorization: Option<&str>) -> Request<Body> {
    let mut req = Request::builder().method(r.method).uri(r.path);
    if let Some(a) = authorization {
        req = req.header("authorization", a);
    }
    for (name, value) in r.extra {
        req = req.header(*name, *value);
    }
    req.body(Body::from(r.body)).unwrap()
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

/// The status, whether a challenge came with it, the code and the retry hint of an answer.
async fn seen(res: Response) -> (u16, bool, String, Option<bool>) {
    let challenged = res.headers().contains_key("www-authenticate");
    let (status, v) = json(res).await;
    assert!(
        !v.to_string().contains("10.0.0.7"),
        "the reason leaked: {v}"
    );
    let code = v["error"]["code"].as_str().unwrap_or_default().to_owned();
    (status, challenged, code, v["error"]["retryable"].as_bool())
}

#[tokio::test]
async fn every_satellite_says_503_unavailable_when_the_authenticator_cannot_answer() {
    for r in ROUTES {
        let res = app(Flaky::new(true), config())
            .oneshot(ask(r, Some(&bearer(TOKEN))))
            .await
            .unwrap();
        let (status, challenged, code, retryable) = seen(res).await;
        assert_eq!(status, 503, "{}", r.name);
        assert!(!challenged, "{}: an outage carries no challenge", r.name);
        assert_eq!(code, "unavailable", "{}", r.name);
        assert_eq!(retryable, Some(true), "{}", r.name);
    }
}

/// A provider that never answers is an outage too, bounded by the call's time limit and not a hang. The outer limit of
/// `within` turns a route that waits for ever into a failure.
#[tokio::test]
async fn every_satellite_says_503_unavailable_when_the_authenticator_never_answers() {
    for r in ROUTES {
        let asked = app(Arc::new(Silent), quick()).oneshot(ask(r, Some(&bearer(TOKEN))));
        let (status, challenged, code, retryable) = seen(within(asked).await.unwrap()).await;
        assert_eq!(status, 503, "{}", r.name);
        assert!(!challenged, "{}: an outage carries no challenge", r.name);
        assert_eq!(code, "unavailable", "{}", r.name);
        assert_eq!(retryable, Some(true), "{}", r.name);
    }
}

/// What a known caller gets, from an authenticator that answers at once. It is the baseline of the next test.
#[tokio::test]
async fn a_known_caller_reaches_every_satellite() {
    for r in ROUTES {
        let res = app(Flaky::new(false), config())
            .oneshot(ask(r, Some(&bearer(TOKEN))))
            .await
            .unwrap();
        let (status, _, code, _) = seen(res).await;
        assert_eq!((status, code.as_str()), r.reached, "{}", r.name);
    }
}

/// An authenticator that answers after a turn of the executor is a good caller on each route. (Were a route still
/// on a path that does not wait, it would say 503 here.)
#[tokio::test]
async fn every_satellite_waits_for_an_authenticator_that_answers_later() {
    for r in ROUTES {
        let res = app(Arc::new(Later), config())
            .oneshot(ask(r, Some(&bearer(TOKEN))))
            .await
            .unwrap();
        let (status, _, code, _) = seen(res).await;
        assert_eq!((status, code.as_str()), r.reached, "{}", r.name);
    }
}

/// A credential that is missing, wrong or badly written is `unauthenticated` with its challenge on each route, from an
/// authenticator that waits as well as from one that does not, and an outage never turns into it.
#[tokio::test]
async fn a_missing_a_wrong_and_a_repeated_credential_are_401_on_every_satellite() {
    let good = bearer(TOKEN);
    let cases: [(&str, Vec<String>); 5] = [
        ("none", vec![]),
        ("wrong", vec![bearer("dev-token-alpha-0")]),
        ("basic", vec!["Basic dev-token-alpha-1".into()]),
        ("twice", vec![good.clone(), good.clone()]),
        ("empty and good", vec!["Bearer".into(), good]),
    ];
    for r in ROUTES {
        for (what, headers) in &cases {
            let mut req = ask(r, None);
            for h in headers {
                req.headers_mut()
                    .append("authorization", h.parse().unwrap());
            }
            let res = app(Arc::new(Later), config()).oneshot(req).await.unwrap();
            let (status, challenged, code, retryable) = seen(res).await;
            assert_eq!(
                (status, challenged, code.as_str(), retryable),
                (401, true, "unauthenticated", Some(false)),
                "{} with {what}",
                r.name
            );
        }
    }
}

/// The client policy is the server's, once, whichever route is asked: a kind the server does not accept and a build
/// that is too old are refused on each satellite, after the caller is known.
#[tokio::test]
async fn the_client_policy_holds_on_every_satellite() {
    let only_web = || Config {
        client_kinds: meldframe_host::AcceptedKinds::parse("web").unwrap(),
        ..config()
    };
    let from_1 = || Config {
        min_client_versions: meldframe_host::MinVersions::parse("agent=1.0.0").unwrap(),
        ..config()
    };
    for r in ROUTES {
        let res = app(Arc::new(Later), only_web())
            .oneshot(ask(r, Some(&bearer(TOKEN))))
            .await
            .unwrap();
        let (status, _, code, _) = seen(res).await;
        assert_eq!(
            (status, code.as_str()),
            (403, "client_kind_refused"),
            "{}",
            r.name
        );
        // The minimum itself passes.
        let mut req = ask(r, Some(&bearer(TOKEN)));
        req.headers_mut()
            .insert(CLIENT_VERSION_HEADER, "1.0.0".parse().unwrap());
        let res = app(Arc::new(Later), from_1()).oneshot(req).await.unwrap();
        let (status, _, code, _) = seen(res).await;
        assert_eq!((status, code.as_str()), r.reached, "{} at 1.0.0", r.name);
        for version in [None, Some("0.9.9"), Some("one")] {
            let mut req = ask(r, Some(&bearer(TOKEN)));
            if let Some(v) = version {
                req.headers_mut()
                    .insert(CLIENT_VERSION_HEADER, v.parse().unwrap());
            }
            let res = app(Arc::new(Later), from_1()).oneshot(req).await.unwrap();
            let (status, _, code, _) = seen(res).await;
            assert_eq!(
                (status, code.as_str()),
                (403, "client_too_old"),
                "{} with {version:?}",
                r.name
            );
        }
    }
}

/// A call costs the principal one call of its budget on every satellite: the first call goes through, and the second
/// finds the bucket empty and is told when to come back.
#[tokio::test]
async fn a_satellite_call_spends_one_call_of_the_budget() {
    let one = || Config {
        per_principal: Rate {
            burst: 1,
            per_second: 1,
        },
        ..config()
    };
    for r in ROUTES {
        let app = app(Arc::new(Later), one());
        let first = seen(
            app.clone()
                .oneshot(ask(r, Some(&bearer(TOKEN))))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!((first.0, first.2.as_str()), r.reached, "{}", r.name);
        let res = app.oneshot(ask(r, Some(&bearer(TOKEN)))).await.unwrap();
        assert!(
            res.headers().contains_key("retry-after"),
            "{}: no Retry-After",
            r.name
        );
        let second = seen(res).await;
        assert_eq!(
            (second.0, second.2.as_str()),
            (429, "rate_limited"),
            "{}",
            r.name
        );
    }
}

/// A request from `ip`: the address the per-address bucket is keyed by comes from the connection.
fn from(ip: [u8; 4], mut req: Request<Body>) -> Request<Body> {
    let addr = std::net::SocketAddr::from((ip, 4000));
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(addr));
    req
}

/// The per-address bucket comes before the token, and a call it refuses spends nothing of the principal's budget, on
/// every satellite: from one address, the second call is 429 whatever token it carries; another address with the same
/// principal is still let in, though the principal's own budget holds only two calls.
#[tokio::test]
async fn the_address_bucket_comes_first_and_a_refusal_by_it_spends_no_principal_budget() {
    let tight = || Config {
        per_client: Rate {
            burst: 1,
            per_second: 1,
        },
        per_principal: Rate {
            burst: 2,
            per_second: 1,
        },
        ..config()
    };
    for r in ROUTES {
        let app = app(Arc::new(Later), tight());
        let ask_from = |ip, token: Option<&str>| {
            app.clone()
                .oneshot(from(ip, ask(r, token.map(bearer).as_deref())))
        };
        let first = seen(ask_from([10, 0, 0, 1], Some(TOKEN)).await.unwrap()).await;
        assert_eq!((first.0, first.2.as_str()), r.reached, "{}", r.name);
        // A wrong token and no token are told to slow down, not that they are wrong.
        for token in [Some("dev-token-alpha-0"), None] {
            let res = ask_from([10, 0, 0, 1], token).await.unwrap();
            assert!(res.headers().contains_key("retry-after"), "{}", r.name);
            let (status, _, code, _) = seen(res).await;
            assert_eq!((status, code.as_str()), (429, "rate_limited"), "{}", r.name);
        }
        // Had the refused calls spent the principal's budget, it would be empty here.
        let other = seen(ask_from([10, 0, 0, 2], Some(TOKEN)).await.unwrap()).await;
        assert_eq!((other.0, other.2.as_str()), r.reached, "{}", r.name);
    }
}
