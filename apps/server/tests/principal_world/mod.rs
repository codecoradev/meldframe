//! The world of the tests of ADR-0022 slice 15a: the whole server, as `main.rs` wires it (every tool, every route that
//! asks a policy), in memory, on a real socket, with an authenticator that knows one person and agents with different
//! caps. Each route is wired with the check the binary builds from the registry (`tool_check`), so a test asks what
//! the real wiring answers for each kind of caller.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use crate::mcp_common::{Harness, Spy, config};
use activity_store::checkpoints::MemoryCheckpoints;
use assets::MemoryBlobs;
use design_review::MemoryReviews;
use meldframe_http::activity::Policies;
use meldframe_http::mcp::Extra;
use meldframe_http::{AuthError, AuthFuture, Authenticator, Credential, Identity};
use meldframe_http_agents::tool_check;
use meldframe_module::RiskTier;
use meldframe_principal::{Principal, Tiers};
use meldframe_server::{Server, SharedServer};
use serde_json::Value;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

/// One caller: its token, its actor and the tiers its credential holds (`None` for a person, who has no cap).
pub struct Who {
    pub name: &'static str,
    pub token: &'static str,
    pub actor: &'static str,
    pub cap: Option<&'static [RiskTier]>,
}

impl Who {
    /// Whether the credential may call a tool of `tier` (a person may all).
    pub fn holds(&self, tier: RiskTier) -> bool {
        self.cap.is_none_or(|c| c.contains(&tier))
    }

    /// Whether the credential is a person's: the only kind that may set a review state or make a checkpoint
    /// (ADR-0022, slice 14), whatever tiers an agent holds.
    pub fn is_person(&self) -> bool {
        self.cap.is_none()
    }
}

pub const BEA: Who = Who {
    name: "person",
    token: "person-token-bea-0001",
    actor: "user:bea",
    cap: None,
};
pub const ALL: Who = Who {
    name: "agent with every tier",
    token: "agent-token-all-0001",
    actor: "agent:all",
    cap: Some(&[RiskTier::Read, RiskTier::Change, RiskTier::Delete]),
};
pub const READER: Who = Who {
    name: "read-capped agent",
    token: "agent-token-read-0001",
    actor: "agent:reader",
    cap: Some(&[RiskTier::Read]),
};
pub const EDITOR: Who = Who {
    name: "agent without delete",
    token: "agent-token-edit-0001",
    actor: "agent:editor",
    cap: Some(&[RiskTier::Read, RiskTier::Change]),
};
pub const WRITER: Who = Who {
    name: "change-only agent",
    token: "agent-token-writ-0001",
    actor: "agent:writer",
    cap: Some(&[RiskTier::Change]),
};
pub const NOBODY: Who = Who {
    name: "agent with no tier",
    token: "agent-token-none-0001",
    actor: "agent:nobody",
    cap: Some(&[]),
};

pub const EVERYONE: [&Who; 6] = [&BEA, &ALL, &READER, &EDITOR, &WRITER, &NOBODY];

/// An agent with every tier whose actor is the person's: the kind of a credential, and not the actor string, decides what
/// it may do (ADR-0022, slice 14). It is outside `EVERYONE`, which the tests of the tools loop over, so that no two
/// callers of those loops share an actor; `Fixed` knows its token.
pub const IMPOSTOR: Who = Who {
    name: "agent that borrows the person's actor",
    token: "agent-token-imp-00001",
    actor: "user:bea",
    cap: Some(&[RiskTier::Read, RiskTier::Change, RiskTier::Delete]),
};

/// A person and an agent of another workspace (`ws_2`), outside `EVERYONE` like `IMPOSTOR`.
pub const CY: Who = Who {
    name: "person of another workspace",
    token: "person-token-cy-00001",
    actor: "user:cy",
    cap: None,
};
pub const CY_AGENT: Who = Who {
    name: "agent of another workspace",
    token: "agent-token-cy-00001",
    actor: "agent:cy",
    cap: Some(&[RiskTier::Read, RiskTier::Change, RiskTier::Delete]),
};

/// The authenticator: the token names one of the callers above, and the kind and cap come from here and nowhere else.
pub struct Fixed;

/// The principal a bearer token of the callers above makes: its kind and cap are the table's.
pub fn who_of(token: &str) -> Option<Principal> {
    let w = EVERYONE
        .iter()
        .chain([&&IMPOSTOR, &&CY, &&CY_AGENT])
        .find(|w| w.token == token)?;
    let ws = if w.token == CY.token || w.token == CY_AGENT.token {
        "ws_2"
    } else {
        "ws_1"
    };
    Some(match w.cap {
        None => Principal::person(ws, w.actor),
        Some(cap) => Principal::agent(ws, w.actor, Tiers::of(cap)),
    })
}

impl Authenticator for Fixed {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        let found = credential.as_bearer().and_then(who_of);
        let answer = found.map(Identity::new).ok_or(AuthError::Unauthenticated);
        Box::pin(std::future::ready(answer))
    }
}

/// What the world is built with: the registry's tool whose policy the asset route reads (a name that is not in the
/// registry is a policy that cannot be read).
pub struct Wiring {
    pub upload_tool: &'static str,
    /// `/mcp` as an OAuth protected resource (ADR-0022, slice 15b), wired as `main.rs` wires it: its two metadata
    /// routes merged and its challenge on the 401 of `/mcp`. `None` is a server with no public origin set.
    pub protected: Option<meldframe_http_agents::Protected>,
    /// The authenticator, when a test needs callers that `Fixed` does not have.
    pub auth: Option<Arc<dyn Authenticator>>,
    /// The limits of the adapter (`None`: the roomy budgets of `config()`).
    pub config: Option<meldframe_http::Config>,
    /// `/mcp` refuses a person's credential (ADR-0022, slice 15c), as `main.rs` sets it with the resource configured.
    pub agents_only: bool,
    /// The routes where a person answers approvals (ADR-0022, slice 17) merged in, as `main.rs` will wire them in 13a.
    pub approvals: bool,
    /// How long an approval lives, in milliseconds (`None`: the server's own).
    pub approval_ttl_ms: Option<u64>,
    /// The file list (ADR-0029): its routes and four tools merged as `main.rs` wires them, with the snapshot route of a file
    /// (`GET /v1/files/{file}`, which shares a path with the rename and the delete) and the live socket, so that a test
    /// can open a stream and see a file deleted under it.
    pub files: bool,
}

impl Default for Wiring {
    fn default() -> Self {
        Wiring {
            upload_tool: assets::UPLOAD_TOOL,
            protected: None,
            auth: None,
            config: None,
            agents_only: false,
            approvals: false,
            approval_ttl_ms: None,
            files: false,
        }
    }
}

pub async fn world() -> Harness {
    world_with(Wiring::default()).await
}

pub async fn world_with(wiring: Wiring) -> Harness {
    let server = Server::assemble();
    let server = match wiring.approval_ttl_ms {
        Some(ms) => server.with_approval_ttl(ms),
        None => server,
    };
    let reg = server.registry();
    let check = |tool: &str| tool_check(reg, tool);
    let capture = check("capture");
    let upload = check(wiring.upload_tool);
    let review = check(design_review::TOOL);
    let export = check(export::TOOL);
    let import = check(variables_import::TOOL);
    let html = check(html_import::TOOL);
    let create = check(meldframe_http::checkpoints::CREATE_TOOL);
    let state_check = check(meldframe_http::checkpoints::STATE_TOOL);
    let file_policies = meldframe_http::files::policies(reg);
    let policies = Policies {
        get_batches: reg.policy_for(meldframe_http::activity::TOOL),
        review: reg.policy_for(meldframe_http::activity::REVIEW_TOOL),
    };
    let shared = Arc::new(SharedServer::new(server));
    let spy = Arc::new(Spy {
        server: shared.clone(),
        submits: AtomicUsize::new(0),
        atomic_submits: AtomicUsize::new(0),
        reads: AtomicUsize::new(0),
    });
    let config = wiring.config.unwrap_or_else(config);
    let clock = config.clock.clone();
    let clock_for_files = clock.clone();
    let auth: Arc<dyn Authenticator> = wiring.auth.unwrap_or_else(|| Arc::new(Fixed));
    let state = meldframe_http::shared(auth, spy.clone(), config);
    let relay = capture::Config {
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
        shared.clone(),
        shared.clone(),
        clock,
        relay,
        meldframe_http::capture::Options {
            policy: capture,
            ..Default::default()
        },
    );
    let mut extra: Vec<Arc<dyn Extra>> = vec![cap.tool()];
    let live = shared.clone();
    let publish: meldframe_http::activity::Publish =
        Arc::new(move |w: &_, f: &_, m| live.publish_with_headroom(w, f, m));
    let gate = meldframe_http::checkpoints::Gate {
        policy: create,
        state_policy: state_check,
        publish: publish.clone(),
        past: shared.clone(),
    };
    let blobs: Arc<dyn assets::BlobStore> = Arc::new(MemoryBlobs::default());
    let files = meldframe_http::assets::Assets::new(
        state.clone(),
        blobs.clone(),
        assets::Usage::new(blobs),
        Arc::new(|_| (0, None)),
        meldframe_http::assets::Options {
            policy: upload,
            ..Default::default()
        },
    );
    extra.push(files.tool());
    extra.push(meldframe_http::review::tool(
        state.clone(),
        shared.clone(),
        Arc::new(MemoryReviews::default()),
        meldframe_http::check_of(
            RiskTier::Read,
            Some(meldframe_module::default_policy(RiskTier::Read)),
        ),
        review,
    ));
    extra.push(meldframe_http::export::tool(
        state.clone(),
        shared.clone(),
        export,
    ));
    extra.push(meldframe_http::variables_import::tool(
        state.clone(),
        import,
    ));
    extra.push(meldframe_http::html_import::tool(
        state.clone(),
        shared.clone(),
        html,
    ));
    extra.push(meldframe_http::variant::tool(state.clone(), shared.clone()));
    let file_routes = if wiring.files {
        let (live, timer) = meldframe_http::live::routes(
            state.clone(),
            shared.clone(),
            meldframe_http::live::LiveConfig::default(),
            clock_for_files,
        );
        tokio::spawn(timer.run());
        meldframe_http::files::install(&state, shared.clone(), &mut extra, file_policies)
            .merge(live)
            .merge(meldframe_http::snapshot::routes(
                state.clone(),
                shared.clone(),
            ))
            .merge(meldframe_http::changes::routes(
                state.clone(),
                shared.clone(),
            ))
    } else {
        axum::Router::new()
    };
    let activity = meldframe_http::activity::install(
        &state,
        Arc::new(activity_store::activity::MemoryBatches::default()),
        shared.clone(),
        publish,
        (&mut extra, policies),
    );
    let checkpoints = meldframe_http::checkpoints::install(
        &state,
        Arc::new(MemoryCheckpoints::default()),
        shared.clone(),
        gate,
    );
    let mcp = meldframe_http::mcp::McpConfig {
        allowed_hosts: Vec::new(),
        extra,
        challenge: wiring.protected.as_ref().map(|p| p.challenger()),
        agents_only: wiring.agents_only,
    };
    let metadata = wiring
        .protected
        .as_ref()
        .map_or_else(axum::Router::new, |p| p.routes(state.clone()));
    let approvals = if wiring.approvals {
        meldframe_http_approvals::routes(state.clone(), shared.clone())
    } else {
        axum::Router::new()
    };
    let app = meldframe_http::routes(state.clone())
        .merge(metadata)
        .merge(approvals)
        .merge(files.routes())
        .merge(file_routes)
        .merge(cap.routes())
        .merge(activity)
        .merge(checkpoints)
        .merge(meldframe_http::mcp::routes(state, spy.clone(), mcp));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    Harness { addr, spy }
}

/// A request to the real socket with `who`'s token: the status and the JSON body (null when there is none).
pub async fn rest(
    h: &Harness,
    who: &Who,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    rest_raw(
        h,
        who,
        method,
        path,
        body.map(|b| b.to_string().into_bytes()),
        "application/json",
    )
    .await
}

pub async fn rest_raw(
    h: &Harness,
    who: &Who,
    method: &str,
    path: &str,
    body: Option<Vec<u8>>,
    content_type: &str,
) -> (u16, Value) {
    let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
    let mut req = reqwest::Client::new()
        .request(method, format!("http://{}{path}", h.addr))
        .bearer_auth(who.token);
    if let Some(b) = body {
        req = req.header("content-type", content_type).body(b);
    }
    let r = req.send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// The code of a refused MCP call, or of a REST answer, and `""` when it is not an error.
pub fn code_of(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("")
}
