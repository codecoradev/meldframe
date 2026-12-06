//! The server of the browser check of the access screens (ADR-0022, slice 19b), in the one place that can compose it before
//! slice 13a wires the same routes into `main.rs`: the sign-in and sign-out routes over the fake provider, the cookie
//! authenticator and the bearer resolver behind one seam, the grants routes, the person's routes for approvals, the tool
//! routes and the live socket, all over a grant table and files in memory, on one loopback port.
//!
//! ```text
//! cargo run -p meldframe-server --example access_seam -- --origin http://127.0.0.1:5173 [--listen 127.0.0.1:0]
//! ```
//!
//! `--origin` is the address the browser opens (the Vite dev server, which forwards `/v1` here with the cookie and no token),
//! because the cookie rules, the `Origin` rule of every write and the redirect the fake provider is registered with all name
//! it. The one line it prints on stdout is `READY {"server": "...", "issuer": "..."}`. Beside the real routes it serves two
//! for the check alone, and only here: `POST /dev/agent-token[?client=name]` (a bearer token the provider would give an agent for the
//! signed-in person, who is the provider's one scripted person) and `POST /dev/sign-in-ends` (the provider tells the server
//! by back channel that the person's sign-in ended). Nothing outside this file reads them; `main.rs` has no such route.
//! This is a development stand-in: the fake provider signs with committed keys and nothing here is for a real deployment.

use axum::extract::{RawQuery, State};
use axum::routing::post;
use axum::{Json, Router};
use meldframe_auth::{LiveGrants, SessionAuthenticator};
use meldframe_fake_idp::{Client, Control, FakeIdp, Settings as FakeSettings};
use meldframe_http::live::{LiveConfig, LiveSource, routes as live_routes};
use meldframe_http::{
    AuthFuture, Authenticator, Config, Credential, PublicOrigin, Rate, RevocationBus, SessionRef,
    Submitter,
};
use meldframe_http_agents::{BearerResolver, Entropy, Protected, TierMode};
use meldframe_http_grants::Grants;
use meldframe_http_oidc::{
    AuthLog, MemoryLog, OidcClient, Settings, SignInConfig, SignInRoutes, SignOutConfig,
    SignOutRoutes, SystemClock,
};
use meldframe_identity::{IdentitySessions, MemoryIdentity, SignupPolicy};
use meldframe_server::{Server, SharedServer};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const WEB: &str = "mf_web_client";
const SECRET: &str = "a-secret-of-the-access-check-web-client";
const AGENT: &str = "mf_agent_client";
const PERSON: &str = "gh_person_1";
const TIERS: &[&str] = &[
    "offline_access",
    "meldframe:read",
    "meldframe:change",
    "meldframe:delete",
];

fn now_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

/// A person's cookie goes to the sign-in sessions, a bearer token to the resolver; the revocation bus is the grants'.
struct Seam {
    sessions: Arc<SessionAuthenticator<IdentitySessions<MemoryIdentity>>>,
    resolver: BearerResolver<MemoryIdentity>,
}

impl Authenticator for Seam {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        if credential.as_bearer().is_some() {
            self.resolver.authenticate(credential)
        } else {
            self.sessions.authenticate(credential)
        }
    }
    fn is_current(&self, session: &SessionRef) -> bool {
        if LiveGrants::owns(session) {
            self.resolver.is_current(session)
        } else {
            self.sessions.is_current(session)
        }
    }
    fn revocations(&self) -> Option<&RevocationBus> {
        self.resolver.revocations()
    }
}

#[derive(Clone)]
struct Dev {
    control: Control,
    idp: Arc<FakeIdp>,
    resource: String,
}

/// `?client=<name>` picks which agent the token is for (the grant is kept for each client of a person); the default is one.
async fn agent_token(State(dev): State<Dev>, RawQuery(query): RawQuery) -> Json<Value> {
    let asked = query.as_deref().and_then(|q| q.strip_prefix("client="));
    let client = asked
        .filter(|c| {
            !c.is_empty() && c.len() <= 40 && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        })
        .unwrap_or(AGENT);
    let token = dev
        .control
        .access_token(client, PERSON, TIERS, &dev.resource);
    Json(json!({ "token": token }))
}

async fn sign_in_ends(State(dev): State<Dev>) -> Json<Value> {
    let delivery = dev
        .idp
        .control()
        .deliver_logout(WEB, Some(PERSON), None)
        .await;
    Json(json!({ "delivered": delivery.is_some() }))
}

fn argument(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

#[tokio::main]
async fn main() {
    let origin = argument("--origin").expect("--origin <the address the browser opens>");
    let listen = argument("--listen").unwrap_or_else(|| "127.0.0.1:0".to_owned());
    let listener = tokio::net::TcpListener::bind(&listen).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let public = PublicOrigin::parse(&origin).expect("--origin is an http or https origin");
    let redirect = format!("{origin}/v1/auth/callback");

    let web = Client::confidential(WEB, SECRET)
        .redirect(&redirect)
        .backchannel_logout(&format!("http://{addr}/v1/auth/backchannel-logout"));
    let agent = Client::public(AGENT).redirect("http://127.0.0.1:33418/callback");
    let idp = Arc::new(
        FakeIdp::start(FakeSettings::new(vec![web, agent]))
            .await
            .unwrap(),
    );
    let oidc_settings = Settings::new(idp.issuer(), WEB, SECRET, &redirect)
        .unwrap()
        .timeout(Duration::from_millis(3000))
        .unwrap();
    let issuer = idp.issuer().to_owned();
    let client = OidcClient::new(oidc_settings.clone(), Arc::new(SystemClock)).unwrap();
    let agent_oidc = OidcClient::new(oidc_settings, Arc::new(SystemClock)).unwrap();
    let resource = format!("{origin}/mcp");
    let protected = Protected::new(&public, &issuer, TierMode::Off).unwrap();

    let store = Arc::new(Mutex::new(MemoryIdentity::new()));
    let log: Arc<dyn AuthLog> = Arc::new(MemoryLog::new());
    let signin = SignInConfig::new(public.clone(), SignupPolicy::Open { max_people: 20 });
    let routes = SignInRoutes::new(signin, client, store.clone(), log).unwrap();
    let signout = SignOutRoutes::new(&routes, SignOutConfig::default()).unwrap();

    let wall: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(now_ms);
    let counter = Arc::new(AtomicU64::new(1));
    let draw = counter.clone();
    let entropy: Entropy = Arc::new(move || {
        let n = draw.fetch_add(1, Ordering::SeqCst);
        let mut bytes = [0u8; meldframe_identity::ID_ENTROPY];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (n as u8).wrapping_mul(31).wrapping_add(i as u8);
        }
        bytes
    });
    let again: Entropy = Arc::new(move || {
        let mut bytes = [0u8; meldframe_identity::ID_ENTROPY];
        bytes[0] = counter.fetch_add(1, Ordering::SeqCst) as u8;
        bytes[1] = 200;
        bytes
    });
    let live = Arc::new(LiveGrants::new(Arc::new(RevocationBus::new())));
    let resolver =
        BearerResolver::new(agent_oidc, &protected, store.clone(), wall.clone(), entropy)
            .bound(live.clone());
    // The cookies are judged by the authenticator of the sign-in routes themselves, so that a sign-out or a back-channel logout,
    // which end the session there, are felt by the next request. (Its own revocation bus is not the grants', so an open socket of a
    // signed-out person closes at its recheck here and not at once: composing one bus for both is slice 13a's.)
    let sessions = routes.authenticator();
    let auth: Arc<dyn Authenticator> = Arc::new(Seam { sessions, resolver });

    let config = Config {
        public_origin: Some(public),
        wall_clock: wall.clone(),
        per_client: Rate {
            burst: 1000,
            per_second: 1000,
        },
        per_principal: Rate {
            burst: 1000,
            per_second: 1000,
        },
        ..Config::default()
    };
    let server = Arc::new(SharedServer::new(Server::assemble().with_live(
        meldframe_server::Config {
            window: 64,
            queue: 64,
            max_streams: 16,
            heartbeat_ms: 15_000,
            dead_after_ms: 120_000,
            stall_ms: 600_000,
        },
        16,
    )));
    let submitter: Arc<dyn Submitter> = server.clone();
    let source: Arc<dyn LiveSource> = server.clone();
    let clock = config.clock.clone();
    let shared = meldframe_http::shared(auth, submitter, config);
    let grants = Arc::new(Grants::new(store.clone(), wall, again, live));
    let (live_route, _timer) = live_routes(shared.clone(), source, LiveConfig::default(), clock);
    let dev = Dev {
        control: idp.control(),
        idp: idp.clone(),
        resource,
    };
    let app = meldframe_http::routes(shared.clone())
        .merge(live_route)
        .merge(meldframe_http_grants::router(shared.clone(), grants))
        .merge(meldframe_http_approvals::routes(shared, server))
        .merge(routes.router())
        .merge(signout.router())
        .merge(
            Router::new()
                .route("/dev/agent-token", post(agent_token))
                .route("/dev/sign-in-ends", post(sign_in_ends))
                .with_state(dev),
        );
    println!(
        "READY {}",
        json!({ "server": format!("http://{addr}"), "issuer": issuer })
    );
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service).await.unwrap();
}
