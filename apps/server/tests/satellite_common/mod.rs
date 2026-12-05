//! The routes that wait for an authenticator besides REST, `/v1/ws` and `/mcp` (the snapshot, the live socket, the
//! asset routes, the capture upload, the activity list and the review setter, and the checkpoint routes), as a
//! table of what each needs to be asked and what a known caller gets from it, with the router that holds them all
//! over one state in memory.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use crate::http_common::json;
use assets::MemoryBlobs;
use axum::{Router, body::Body, http::Request, response::Response};
use capture::Config as RelayConfig;
use checkpoint_store::MemoryCheckpoints;
use meldframe_http::checkpoints::Gate;
use meldframe_http::live::LiveConfig;
use meldframe_http::{Authenticator, Config, shared as shared_state};
use meldframe_server::{Server, SharedServer};
use std::sync::Arc;

/// What a route needs to be asked: its name for a failure message, the verb, the path, and the headers it
/// insists on besides the token.
pub struct Route {
    pub name: &'static str,
    pub method: &'static str,
    pub path: &'static str,
    pub extra: &'static [(&'static str, &'static str)],
    pub body: &'static str,
    /// The status and the code a known caller gets from it on a server that holds nothing.
    pub reached: (u16, &'static str),
}

pub const JSON: &[(&str, &str)] = &[("content-type", "application/json")];

pub const ROUTES: &[Route] = &[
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
pub fn app(auth: Arc<dyn Authenticator>, config: Config) -> Router {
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
        policy: meldframe_http::check_of(
            meldframe_module::RiskTier::Change,
            Some(meldframe_module::Policy::Auto),
        ),
        state_policy: meldframe_http::check_of(
            meldframe_module::RiskTier::Read,
            Some(meldframe_module::Policy::Auto),
        ),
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

pub fn ask(r: &Route, authorization: Option<&str>) -> Request<Body> {
    let mut req = Request::builder().method(r.method).uri(r.path);
    if let Some(a) = authorization {
        req = req.header("authorization", a);
    }
    for (name, value) in r.extra {
        req = req.header(*name, *value);
    }
    req.body(Body::from(r.body)).unwrap()
}

pub fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

/// The status, whether a challenge came with it, the code and the retry hint of an answer.
pub async fn seen(res: Response) -> (u16, bool, String, Option<bool>) {
    let challenged = res.headers().contains_key("www-authenticate");
    let (status, v) = json(res).await;
    assert!(
        !v.to_string().contains("10.0.0.7"),
        "the reason leaked: {v}"
    );
    let code = v["error"]["code"].as_str().unwrap_or_default().to_owned();
    (status, challenged, code, v["error"]["retryable"].as_bool())
}
