//! The world of the grants routes: two people with a session each (in two workspaces), an agent that comes with a bearer
//! token of the fake provider, the resolver and the cookie authenticator behind one `Authenticator` and one revocation
//! bus, the routes over the same grant table, and one clock that all of them read.
#![allow(dead_code)]

pub mod agent;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header::HeaderMap};
use http_body_util::BodyExt;
use meldframe_auth::{
    AuthError, AuthFuture, Authenticator, Credential, Identity, LiveGrants, PublicOrigin,
    RevocationBus, SessionAuthenticator, SessionLimits, SessionRef, WallClock,
};
use meldframe_fake_idp::{Client, Clock as FakeClock, FakeIdp, Settings as FakeSettings};
use meldframe_host::batch::Guard;
use meldframe_host::{Accepted, Op, Principal};
use meldframe_http::{Config, Failure, Submitter};
use meldframe_http_agents::{BearerResolver, Entropy, Protected, TierMode};
use meldframe_http_grants::{Audit, Event, Grants, OnEnded, router};
use meldframe_http_oidc::{AuthLog, Clock, MemoryLog, OidcClient, RevokeWorker, Settings};
use meldframe_identity::{
    Grant, GrantId, GrantState, IdentitySessions, IdentityStore, MemoryIdentity, NewIds,
    NewSession, SessionName, SignIn, SignedIn, SignupPolicy, Subject,
};
use meldframe_module::RiskTier;
use serde_json::Value;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;

pub const NOW: u64 = 1_800_000_000;
pub const APP: &str = "https://meldframe.example";
pub const RESOURCE: &str = "https://meldframe.example/mcp";
pub const AGENT: &str = "agent_client";
pub const OTHER_AGENT: &str = "other_agent_client";
pub const ADA: &str = "user-ada";
pub const BOB: &str = "user-bob";
pub const ADA_COOKIE: &str = "__Host-mf_sid=ada-session-cookie-0123456789";
pub const BOB_COOKIE: &str = "__Host-mf_sid=bob-session-cookie-0123456789";
pub const ALL: &[&str] = &[
    "offline_access",
    "meldframe:read",
    "meldframe:change",
    "meldframe:delete",
];

#[derive(Debug)]
struct Mine(AtomicU64);

impl Clock for Mine {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// One wall clock for the client, the fake, the resolver, the sessions and the routes.
#[derive(Clone)]
pub struct Time {
    mine: Arc<Mine>,
    theirs: FakeClock,
}

impl Time {
    pub fn at(secs: u64) -> Time {
        Time {
            mine: Arc::new(Mine(AtomicU64::new(secs))),
            theirs: FakeClock::fixed(secs),
        }
    }
    pub fn now(&self) -> u64 {
        self.mine.now()
    }
    pub fn advance(&self, secs: u64) {
        let to = self.now() + secs;
        self.mine.0.store(to, Ordering::SeqCst);
        self.theirs.set(to);
    }
    pub fn clock(&self) -> Arc<dyn Clock> {
        self.mine.clone()
    }
    pub fn wall(&self) -> WallClock {
        let mine = self.mine.clone();
        Arc::new(move || mine.now() * 1000)
    }
    pub fn ms(&self) -> u64 {
        self.now() * 1000
    }
}

/// The cookie of a person's session through a real `SessionAuthenticator`, a bearer token through the resolver.
pub struct Both {
    pub sessions: SessionAuthenticator<Arc<IdentitySessions<MemoryIdentity>>>,
    pub resolver: BearerResolver<MemoryIdentity>,
    /// The actor and workspace of an agent that borrows a person's name (the token [`IMPOSTOR`]).
    pub impostor: (String, String),
}

/// A bearer token that the test authenticator takes as an agent whose actor is Ada's `person:<id>`: the kind of a
/// credential, and not the actor string, says who is acting.
pub const IMPOSTOR: &str = "impostor-token-0123456789";

impl Authenticator for Both {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        if credential.as_bearer() == Some(IMPOSTOR) {
            let (workspace, actor) = self.impostor.clone();
            let who = Identity::new(Principal::new(workspace, actor));
            return Box::pin(std::future::ready(Ok(who)));
        }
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

/// These routes never write a file.
struct Idle;

impl Submitter for Idle {
    fn submit(
        &self,
        _: &str,
        _: &str,
        _: &Principal,
        _: Vec<Op>,
    ) -> Result<Vec<Accepted>, Failure> {
        Err(Failure::Unavailable("not used".into()))
    }
    fn submit_atomic(
        &self,
        _: &str,
        _: &str,
        _: &Principal,
        _: Vec<Op>,
        _: Vec<Guard>,
    ) -> Result<Vec<Accepted>, Failure> {
        Err(Failure::Unavailable("not used".into()))
    }
}

/// What the routes answered.
#[derive(Debug)]
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub text: String,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|e| panic!("{e}: {}", self.text))
    }
    pub fn code(&self) -> String {
        self.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    }
    pub fn status(&self) -> u16 {
        self.status.as_u16()
    }
}

pub struct World {
    pub time: Time,
    pub idp: FakeIdp,
    pub store: Arc<Mutex<MemoryIdentity>>,
    pub ada: SignedIn,
    pub bob: SignedIn,
    pub live: Arc<LiveGrants>,
    pub auth: Arc<Both>,
    pub router: Router,
    pub audit: Arc<Mutex<Vec<Event>>>,
    pub ended: Arc<Mutex<Vec<String>>>,
    /// The worker that makes the calls a revoke queues, its auth log, and how many times the routes woke it.
    pub worker: Arc<RevokeWorker<MemoryIdentity>>,
    pub log: Arc<MemoryLog>,
    pub wakes: Arc<AtomicUsize>,
}

pub async fn world() -> World {
    build(Config::default()).await
}

/// A world whose routes run under `tune` of the transport's limits.
pub async fn world_with(tune: impl FnOnce(&mut Config)) -> World {
    let mut config = Config::default();
    tune(&mut config);
    build(config).await
}

async fn build(mut config: Config) -> World {
    let time = Time::at(NOW);
    let mut settings = FakeSettings::new(vec![
        Client::confidential("web", "a-secret-of-the-test-web-client")
            .redirect("https://meldframe.example/v1/auth/callback")
            .may_revoke_grants(),
        Client::public(AGENT).redirect("http://127.0.0.1:33418/callback"),
        Client::public(OTHER_AGENT).redirect("http://127.0.0.1:33419/callback"),
    ]);
    settings.clock = time.fake_clock();
    let idp = FakeIdp::start(settings).await.expect("the fake starts");
    let oidc = OidcClient::new(
        Settings::new(
            idp.issuer(),
            "web",
            "a-secret-of-the-test-web-client",
            "https://meldframe.example/v1/auth/callback",
        )
        .expect("settings")
        .timeout(Duration::from_millis(1500))
        .expect("a limit"),
        time.clock(),
    )
    .expect("a client");
    let issuer = oidc.settings().issuer().to_owned();
    // The person the fake signs in for a flow with a refresh token is Ada, whose subject the grants are made for.
    idp.control().person(Some(meldframe_fake_idp::Person {
        sub: ADA.to_owned(),
        name: "Ada".to_owned(),
    }));
    let origin = PublicOrigin::parse(APP).unwrap();
    let protected = Protected::new(&origin, &issuer, TierMode::Off).unwrap();

    let mut memory = MemoryIdentity::new();
    let policy = SignupPolicy::Open { max_people: 100 };
    let ada = memory
        .sign_in(SignIn::new(
            Subject::new(&issuer, ADA).unwrap(),
            "Ada",
            NewIds::from_entropy(&[7; 26]),
            policy,
        ))
        .expect("ada");
    let bob = memory
        .sign_in(SignIn::new(
            Subject::new(&issuer, BOB).unwrap(),
            "Bob",
            NewIds::from_entropy(&[8; 26]),
            policy,
        ))
        .expect("bob");
    let limits = SessionLimits::default();
    for (who, cookie) in [(&ada, ADA_COOKIE), (&bob, BOB_COOKIE)] {
        let value = cookie.split_once('=').unwrap().1;
        let new = NewSession::new(
            SessionName::of(value),
            who.person.id.clone(),
            who.workspace.clone(),
            None,
        )
        .unwrap();
        memory
            .start_session(new, time.ms(), &limits)
            .expect("a session");
    }
    let store = Arc::new(Mutex::new(memory));

    let counter = Arc::new(AtomicU64::new(1));
    let entropy: Entropy = {
        let counter = counter.clone();
        Arc::new(move || bytes_of(counter.fetch_add(1, Ordering::SeqCst)))
    };
    let live = Arc::new(LiveGrants::new(Arc::new(RevocationBus::new())));
    let auth_log = Arc::new(MemoryLog::new());
    let worker = RevokeWorker::new(store.clone(), oidc.clone(), time.wall())
        .logged(auth_log.clone() as Arc<dyn AuthLog>);
    let resolver = BearerResolver::new(oidc, &protected, store.clone(), time.wall(), entropy)
        .bound(live.clone());
    let lookup = Arc::new(IdentitySessions::new(store.clone(), time.wall(), limits));
    let sessions =
        SessionAuthenticator::new(lookup, time.wall(), limits).on_bus(live.bus().clone());
    let impostor = (ada.workspace.as_str().to_owned(), ada.person.id.actor());
    let auth = Arc::new(Both {
        sessions,
        resolver,
        impostor,
    });

    config.public_origin = Some(origin);
    config.wall_clock = time.wall();
    let shared = meldframe_http::shared(auth.clone(), Arc::new(Idle), config);

    let audit: Arc<Mutex<Vec<Event>>> = Arc::default();
    let ended: Arc<Mutex<Vec<String>>> = Arc::default();
    let (log, gone) = (audit.clone(), ended.clone());
    let again: Entropy = Arc::new(move || bytes_of(1000 + counter.fetch_add(1, Ordering::SeqCst)));
    let audited: Audit = Arc::new(move |e| log.lock().unwrap().push(e.clone()));
    let on_ended: OnEnded = Arc::new(move |g| gone.lock().unwrap().push(g.id.as_str().to_owned()));
    let wakes = Arc::new(AtomicUsize::new(0));
    let woken = wakes.clone();
    let grants = Grants::new(store.clone(), time.wall(), again, live.clone())
        .audited(audited)
        .on_ended(on_ended)
        .on_revoke_queued(Arc::new(move || {
            woken.fetch_add(1, Ordering::SeqCst);
        }));
    let router = router(shared, Arc::new(grants));
    World {
        time,
        idp,
        store,
        ada,
        bob,
        live,
        auth,
        router,
        audit,
        ended,
        worker: Arc::new(worker),
        log: auth_log,
        wakes,
    }
}

fn bytes_of(n: u64) -> [u8; meldframe_identity::ID_ENTROPY] {
    let mut bytes = [0u8; meldframe_identity::ID_ENTROPY];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = (n as u8).wrapping_mul(31).wrapping_add(i as u8);
    }
    bytes
}

impl Time {
    pub fn fake_clock(&self) -> FakeClock {
        self.theirs.clone()
    }
}

/// How a test asks: the method, the path, the headers, and a body.
pub struct Ask<'a> {
    pub method: &'a str,
    pub path: String,
    pub headers: Vec<(&'a str, String)>,
    pub body: String,
}

impl<'a> Ask<'a> {
    fn of(method: &'a str, path: &str) -> Self {
        Ask {
            method,
            path: path.to_owned(),
            headers: Vec::new(),
            body: String::new(),
        }
    }
    pub fn get(path: &str) -> Self {
        Self::of("GET", path)
    }
    pub fn post(path: &str) -> Self {
        Self::of("POST", path)
    }
    pub fn delete(path: &str) -> Self {
        Self::of("DELETE", path)
    }
    pub fn header(mut self, name: &'a str, value: &str) -> Self {
        self.headers.push((name, value.to_owned()));
        self
    }
    pub fn body(mut self, text: &str) -> Self {
        self.body = text.to_owned();
        self
    }
    /// As the page of the server: the cookie, and the origin of the page.
    pub fn page(self, cookie: &str) -> Self {
        self.header("cookie", cookie).header("origin", APP)
    }
    pub fn bearer(self, token: &str) -> Self {
        self.header("authorization", &format!("Bearer {token}"))
    }
}

impl World {
    /// Sends `ask` from the address `ip`.
    pub async fn from(&self, ip: [u8; 4], ask: Ask<'_>) -> Answer {
        let mut req = Request::builder()
            .method(ask.method)
            .uri(&ask.path)
            .extension(ConnectInfo(SocketAddr::from((ip, 4000))));
        for (name, value) in &ask.headers {
            req = req.header(*name, value);
        }
        let req = req.body(Body::from(ask.body)).unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let (parts, body) = res.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Answer {
            status: parts.status,
            headers: parts.headers,
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    pub async fn send(&self, ask: Ask<'_>) -> Answer {
        self.from([10, 0, 0, 1], ask).await
    }

    /// An access token of the agent client for the right resource, with every tier word.
    pub fn token(&self) -> String {
        self.token_of(AGENT, ADA)
    }

    pub fn token_of(&self, client: &str, sub: &str) -> String {
        self.idp.control().access_token(client, sub, ALL, RESOURCE)
    }

    /// The agent's call: the identity its token makes, or why not.
    pub async fn call(&self, token: &str) -> Result<Identity, AuthError> {
        self.auth.authenticate(Credential::bearer(token)).await
    }

    /// The code a call is refused with.
    pub async fn refused(&self, token: &str) -> &'static str {
        match self.call(token).await {
            Ok(who) => panic!("expected a refusal, got {:?}", who.principal()),
            Err(AuthError::Denied(d)) => d.code(),
            Err(other) => panic!("expected a denial, got {other:?}"),
        }
    }

    /// The agent comes with a token and is told its grant is pending: the pending grant.
    pub async fn pending(&self) -> Grant {
        self.pending_for(AGENT, ADA, &self.ada).await
    }

    pub async fn pending_for(&self, client: &str, sub: &str, who: &SignedIn) -> Grant {
        let token = self.token_of(client, sub);
        assert_eq!(self.refused(&token).await, "grant_pending");
        self.grants_of(who)
            .into_iter()
            .find(|g| g.client.as_str() == client)
            .expect("a pending grant")
    }

    pub fn grants_of(&self, who: &SignedIn) -> Vec<Grant> {
        self.store
            .lock()
            .unwrap()
            .grants_of(&who.person.id)
            .unwrap()
    }

    pub fn grant(&self, id: &str) -> Grant {
        let id = GrantId::parse(id).unwrap();
        self.store
            .lock()
            .unwrap()
            .grant(&id)
            .unwrap()
            .expect("a grant")
    }

    pub fn state(&self, id: &str) -> GrantState {
        self.grant(id).state
    }

    pub fn audited(&self) -> Vec<(&'static str, &'static str)> {
        self.audit
            .lock()
            .unwrap()
            .iter()
            .map(|e| (e.kind, e.code))
            .collect()
    }

    pub fn tiers(&self, grant: &Value) -> Vec<String> {
        grant["cap"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_owned())
            .collect()
    }
}

pub fn path(id: &str, verb: &str) -> String {
    if verb.is_empty() {
        format!("/v1/grants/{id}")
    } else {
        format!("/v1/grants/{id}/{verb}")
    }
}

pub const READ: RiskTier = RiskTier::Read;
