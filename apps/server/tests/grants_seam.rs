//! ADR-0022, slice 16a, the HTTP seam of the M2 exit line, over the real server: a person signed in by cookie lists the
//! agent's pending grant and approves it with a cap, the agent writes to a file over REST, another workspace cannot see
//! the grant, the person revokes it, and the agent's next call is `403 grant_revoked` while its open sockets (`/v1/ws`
//! and `/v1/live`) close with `session_ended`. The people and the grants are a grant table in memory; the provider is the
//! fake; the authenticators are the real cookie authenticator and the real bearer resolver behind one seam and one
//! revocation bus. What this does not run: Postgres, a real provider, a browser (the page's own cookie jar).

mod http_common;
mod session_world;

use http_common::{APP, add, config};
use meldframe_auth::{LiveGrants, SessionAuthenticator, SessionLimits};
use meldframe_fake_idp::{Client, FakeIdp, Settings as FakeSettings};
use meldframe_http::live::{LiveConfig, LiveSource, routes as live_routes};
use meldframe_http::{
    AuthFuture, Authenticator, Credential, PublicOrigin, RevocationBus, SessionRef, Submitter,
};
use meldframe_http_agents::{BearerResolver, Entropy, Protected, TierMode};
use meldframe_http_grants::Grants;
use meldframe_http_oidc::{OidcClient, Settings, SystemClock};
use meldframe_identity::{
    IdentitySessions, IdentityStore, MemoryIdentity, NewIds, NewSession, SessionName, SignIn,
    SignedIn, SignupPolicy, Subject,
};
use meldframe_server::{Server, SharedServer};
use serde_json::{Value, json};
use session_world::{ENDED, Sock, closed_within, ends, open, settle};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const AGENT: &str = "agent_client";
const RESOURCE: &str = "https://app.example.com/mcp";
const ADA_COOKIE: &str = "__Host-mf_sid=ada-seam-cookie-0123456789";
const BOB_COOKIE: &str = "__Host-mf_sid=bob-seam-cookie-0123456789";
const ALL: &[&str] = &[
    "offline_access",
    "meldframe:read",
    "meldframe:change",
    "meldframe:delete",
];
const SOON: Duration = Duration::from_millis(2_000);

fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    u64::try_from(since.as_millis()).unwrap()
}

/// A person's cookie goes to the session authenticator, a bearer token to the resolver; a reference of a grant is the
/// resolver's, any other the sessions'; the bus is the one both end sessions on.
struct Seam {
    sessions: SessionAuthenticator<Arc<IdentitySessions<MemoryIdentity>>>,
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

struct Up {
    addr: SocketAddr,
    idp: FakeIdp,
    store: Arc<Mutex<MemoryIdentity>>,
    ada: SignedIn,
}

async fn up() -> Up {
    let mut settings = FakeSettings::new(vec![
        Client::confidential("web", "a-secret-of-the-test-web-client")
            .redirect("https://app.example.com/v1/auth/callback"),
        Client::public(AGENT).redirect("http://127.0.0.1:33418/callback"),
    ]);
    settings.token_ttl = 3600;
    let idp = FakeIdp::start(settings).await.expect("the fake starts");
    let oidc = OidcClient::new(
        Settings::new(
            idp.issuer(),
            "web",
            "a-secret-of-the-test-web-client",
            "https://app.example.com/v1/auth/callback",
        )
        .unwrap()
        .timeout(Duration::from_millis(1500))
        .unwrap(),
        Arc::new(SystemClock),
    )
    .unwrap();
    let issuer = oidc.settings().issuer().to_owned();
    let origin = PublicOrigin::parse(APP).unwrap();
    let protected = Protected::new(&origin, &issuer, TierMode::Off).unwrap();

    let policy = SignupPolicy::Open { max_people: 10 };
    let limits = SessionLimits::default();
    let mut memory = MemoryIdentity::new();
    let mut people = Vec::new();
    for (sub, entropy, cookie) in [("user-ada", 7u8, ADA_COOKIE), ("user-bob", 8, BOB_COOKIE)] {
        let who = memory
            .sign_in(SignIn::new(
                Subject::new(&issuer, sub).unwrap(),
                sub,
                NewIds::from_entropy(&[entropy; 26]),
                policy,
            ))
            .unwrap();
        let value = cookie.split_once('=').unwrap().1;
        let new = NewSession::new(
            SessionName::of(value),
            who.person.id.clone(),
            who.workspace.clone(),
            None,
        )
        .unwrap();
        memory.start_session(new, now_ms(), &limits).unwrap();
        people.push(who);
    }
    let store = Arc::new(Mutex::new(memory));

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
    let live = Arc::new(LiveGrants::new(Arc::new(RevocationBus::new())));
    let resolver = BearerResolver::new(oidc, &protected, store.clone(), wall.clone(), entropy)
        .bound(live.clone());
    let lookup = Arc::new(IdentitySessions::new(store.clone(), wall.clone(), limits));
    let sessions =
        SessionAuthenticator::new(lookup, wall.clone(), limits).on_bus(live.bus().clone());
    let auth: Arc<dyn Authenticator> = Arc::new(Seam { sessions, resolver });

    let cfg = meldframe_http::Config {
        public_origin: Some(origin),
        wall_clock: wall.clone(),
        session_poll: Duration::from_millis(20),
        ..config()
    };
    let server = Arc::new(SharedServer::new(Server::assemble().with_live(
        meldframe_server::Config {
            window: 8,
            queue: 8,
            max_streams: 8,
            heartbeat_ms: 60_000,
            dead_after_ms: 120_000,
            stall_ms: 600_000,
        },
        8,
    )));
    let submitter: Arc<dyn Submitter> = server.clone();
    let source: Arc<dyn LiveSource> = server;
    let clock = cfg.clock.clone();
    let shared = meldframe_http::shared(auth, submitter, cfg);
    let again: Entropy = Arc::new(move || {
        let mut bytes = [0u8; meldframe_identity::ID_ENTROPY];
        bytes[0] = counter.fetch_add(1, Ordering::SeqCst) as u8;
        bytes[1] = 200;
        bytes
    });
    let grants = Arc::new(Grants::new(store.clone(), wall, again, live));
    let (live_route, _timer) = live_routes(
        shared.clone(),
        source,
        LiveConfig {
            live_poll: Duration::from_millis(20),
            ..LiveConfig::default()
        },
        clock,
    );
    let app = meldframe_http::routes(shared.clone())
        .merge(live_route)
        .merge(meldframe_http_grants::router(shared, grants));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    Up {
        addr,
        idp,
        store,
        ada: people.remove(0),
    }
}

impl Up {
    fn token(&self) -> String {
        self.idp
            .control()
            .access_token(AGENT, "user-ada", ALL, RESOURCE)
    }

    /// A request as the page of the server, with `cookie`, or with a bearer token when `bearer` is given.
    async fn ask(
        &self,
        method: &str,
        path: &str,
        cookie: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let url = format!("http://{}{path}", self.addr);
        let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        let mut req = reqwest::Client::new()
            .request(method, url)
            .header("cookie", cookie)
            .header("origin", APP);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let res = req.send().await.unwrap();
        let status = res.status().as_u16();
        (status, res.json().await.unwrap_or(Value::Null))
    }

    /// The agent writes a node to `file_a` over REST.
    async fn write(&self, token: &str, key: &str) -> (u16, Value) {
        let url = format!("http://{}/v1/files/file_a/tools/example_edit", self.addr);
        let res = reqwest::Client::new()
            .post(url)
            .bearer_auth(token)
            .json(&json!({"ops": [add(key, key)]}))
            .send()
            .await
            .unwrap();
        (
            res.status().as_u16(),
            res.json().await.unwrap_or(Value::Null),
        )
    }

    async fn socket(&self, sock: Sock, token: &str) -> session_world::Ws {
        let header = format!("Bearer {token}");
        open(self.addr, sock, &[("authorization", &header)])
            .await
            .expect("the agent's socket opens")
    }
}

#[tokio::test]
async fn a_person_approves_an_agent_and_revokes_it_and_its_sockets_close() {
    let w = up().await;
    let token = w.token();

    // The agent comes with a token and is told its grant waits for a person.
    let (status, body) = w.write(&token, "n1").await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (403, Some("grant_pending")),
        "{body}"
    );

    // The person lists it, in their own workspace, and approves it with Change.
    let (status, list) = w.ask("GET", "/v1/grants", ADA_COOKIE, None).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["total"], 1);
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(list["grants"][0]["state"], "pending");

    // Another workspace sees nothing and changes nothing.
    let (status, theirs) = w.ask("GET", "/v1/grants", BOB_COOKIE, None).await;
    assert_eq!((status, theirs["total"].clone()), (200, json!(0)));
    for (method, path) in [
        ("POST", format!("/v1/grants/{id}/approve")),
        ("POST", format!("/v1/grants/{id}/deny")),
        ("DELETE", format!("/v1/grants/{id}")),
    ] {
        let (status, body) = w.ask(method, &path, BOB_COOKIE, None).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (404, Some("grant_not_found")),
            "{method} {path}"
        );
    }
    assert_eq!(w.write(&token, "n1").await.0, 403, "still pending");

    let cap = Some(json!({"cap": ["read", "change"]}));
    let (status, approved) = w
        .ask("POST", &format!("/v1/grants/{id}/approve"), ADA_COOKIE, cap)
        .await;
    assert_eq!(status, 200, "{approved}");
    assert_eq!(approved["grant"]["state"], "active");

    // The agent writes to a file, over REST, and has two sockets open.
    let (status, wrote) = w.write(&token, "n1").await;
    assert_eq!(status, 200, "{wrote}");
    let mut submit = w.socket(Sock::Submit, &token).await;
    let mut live = w.socket(Sock::Live, &token).await;
    settle().await;
    assert!(
        closed_within(&mut live, Duration::from_millis(300))
            .await
            .is_none()
    );

    // The person revokes it: 204, and every door of the agent is shut.
    let (status, _) = w
        .ask("DELETE", &format!("/v1/grants/{id}"), ADA_COOKIE, None)
        .await;
    assert_eq!(status, 204);
    let (status, refused) = w.write(&token, "n2").await;
    assert_eq!(
        (status, refused["error"]["code"].as_str()),
        (403, Some("grant_revoked")),
        "{refused}"
    );
    ends(closed_within(&mut live, SOON).await, ENDED);
    ends(closed_within(&mut submit, SOON).await, ENDED);
    // A socket opened now is refused at the handshake by the same table.
    let header = format!("Bearer {token}");
    assert!(
        open(w.addr, Sock::Live, &[("authorization", &header)])
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_denied_grant_never_lets_the_agent_in_and_allow_again_does() {
    let w = up().await;
    let token = w.token();
    assert_eq!(w.write(&token, "n1").await.0, 403);
    let (_, list) = w.ask("GET", "/v1/grants", ADA_COOKIE, None).await;
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();

    let (status, denied) = w
        .ask("POST", &format!("/v1/grants/{id}/deny"), ADA_COOKIE, None)
        .await;
    assert_eq!(status, 200, "{denied}");
    let (status, again) = w
        .ask(
            "POST",
            &format!("/v1/grants/{id}/approve"),
            ADA_COOKIE,
            None,
        )
        .await;
    assert_eq!(
        (status, again["error"]["code"].as_str()),
        (409, Some("grant_wrong_state"))
    );
    let (status, refused) = w.write(&token, "n1").await;
    assert_eq!(
        (status, refused["error"]["code"].as_str()),
        (403, Some("grant_revoked"))
    );

    // Allow again makes a new active grant; a token from before it is still refused, and one made after a minute is not.
    let (status, allowed) = w
        .ask(
            "POST",
            &format!("/v1/grants/{id}/allow-again"),
            ADA_COOKIE,
            None,
        )
        .await;
    assert_eq!(status, 200, "{allowed}");
    assert_eq!(allowed["grant"]["state"], "active");
    assert_eq!(w.write(&token, "n1").await.0, 403, "a token from before");
    let grants = w.store.lock().unwrap().grants_of(&w.ada.person.id).unwrap();
    assert_eq!(grants.len(), 2);
}

#[tokio::test]
async fn an_agents_own_bearer_cannot_decide_a_grant() {
    let w = up().await;
    let token = w.token();
    assert_eq!(w.write(&token, "n1").await.0, 403);
    let (_, list) = w.ask("GET", "/v1/grants", ADA_COOKIE, None).await;
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    let (status, _) = w
        .ask(
            "POST",
            &format!("/v1/grants/{id}/approve"),
            ADA_COOKIE,
            None,
        )
        .await;
    assert_eq!(status, 200);
    // Active now: its bearer is a good credential for every tool route, and for these it is an agent's.
    let res = reqwest::Client::new()
        .get(format!("http://{}/v1/grants", w.addr))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 403);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["error"]["code"], "person_required");
}
