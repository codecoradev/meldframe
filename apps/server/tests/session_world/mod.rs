//! The world of the socket tests of slice 3b: a real `SessionAuthenticator` over a test store, authenticators that
//! make an identity with an expiry or a session, a server on a real listener, a wall clock the test moves, and the
//! helpers to open the two sockets and read what closes them.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use crate::http_common::{APP, COOKIE, Fake, TOKEN, add, config};
use futures_util::{SinkExt, StreamExt};
use meldframe_host::Principal;
use meldframe_http::live::{LiveConfig, LiveSource, live_router};
use meldframe_http::{
    AuthError, AuthFuture, Authenticator, Config, Credential, Identity, LookupFuture, PublicOrigin,
    RevocationBus, SessionAuthenticator, SessionLimits, SessionLookup, SessionRecord, SessionRef,
    Submitter,
};
use meldframe_server::{Server, SharedServer};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

pub type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub const SID: &str = "sid-alpha-0123456789";
pub const START: u64 = 5_000_000;
pub const LIMITS: SessionLimits = SessionLimits {
    idle_ms: 1_000,
    absolute_ms: 100_000,
};

/// A store over a map: what is in it is a session that has not ended.
#[derive(Default)]
pub struct Rows(Mutex<HashMap<SessionRef, SessionRecord>>);

impl Rows {
    /// Adds a session that has not ended.
    pub fn add(&self, session: SessionRef, record: SessionRecord) {
        self.0.lock().unwrap().insert(session, record);
    }
}

impl SessionLookup for Rows {
    fn name(&self, cookie: &str) -> SessionRef {
        SessionRef::new(format!("h:{cookie}"))
    }
    fn find<'a>(&'a self, session: &'a SessionRef) -> LookupFuture<'a> {
        let found = self.0.lock().unwrap().get(session).cloned();
        Box::pin(std::future::ready(Ok(found)))
    }
    fn touch(&self, _: &SessionRef, _: u64) {}
}

/// Takes the session cookie of [`SID`] through a real `SessionAuthenticator`, and [`TOKEN`] as a bearer token that
/// expires at `bearer_exp` (never when 0). `quiet` gives the sockets a bus nobody publishes on, which is a revocation
/// whose message was lost; `actives` counts what the sockets said of the client's own frames.
pub struct Mixed {
    pub sessions: SessionAuthenticator<Arc<Rows>>,
    pub bearer_exp: AtomicU64,
    pub quiet: Option<RevocationBus>,
    pub actives: AtomicUsize,
}

impl Authenticator for Mixed {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        match credential.as_bearer() {
            Some(TOKEN) => {
                let id = Identity::new(Principal::new("ws_1", "agent:alpha"));
                let exp = self.bearer_exp.load(SeqCst);
                let id = if exp == 0 { id } else { id.with_expiry(exp) };
                Box::pin(std::future::ready(Ok(id)))
            }
            Some(_) => Box::pin(std::future::ready(Err(AuthError::Unauthenticated))),
            None => self.sessions.authenticate(credential),
        }
    }
    fn is_current(&self, session: &SessionRef) -> bool {
        self.sessions.is_current(session)
    }
    fn active(&self, session: &SessionRef) {
        self.actives.fetch_add(1, SeqCst);
        self.sessions.active(session);
    }
    fn revocations(&self) -> Option<&RevocationBus> {
        self.quiet.as_ref().or_else(|| self.sessions.revocations())
    }
}

/// Makes an identity with a session and says nothing of whether it lives: the defaults of the seam.
pub struct Mute;

impl Authenticator for Mute {
    fn authenticate<'a>(&'a self, _: Credential<'a>) -> AuthFuture<'a> {
        let id =
            Identity::new(Principal::new("ws_1", "agent:alpha")).with_session(SessionRef::new("s"));
        Box::pin(std::future::ready(Ok(id)))
    }
}

pub struct Env {
    pub addr: SocketAddr,
    pub auth: Arc<Mixed>,
    pub rows: Arc<Rows>,
    pub clock: Arc<AtomicU64>,
    pub fake: Arc<Fake>,
}

impl Env {
    pub fn at(&self, ms: u64) {
        self.clock.store(ms, SeqCst);
    }
    /// Enough revocations of other sessions that the bus has forgotten the one before them: a socket that looks next
    /// finds the bus cannot tell. Nothing is awaited, so on the one thread of a test no look comes between a
    /// `revoke` and this.
    pub fn lose_window(&self) {
        let bus = self.auth.revocations().unwrap();
        for i in 0..=RevocationBus::WINDOW {
            bus.publish(SessionRef::new(format!("other-{i}")));
        }
    }
    /// The session of the test ends: in the store first, then in the authenticator, which tells the bus.
    pub fn revoke(&self) {
        let s = self.rows.name(SID);
        self.rows.0.lock().unwrap().remove(&s);
        self.auth.sessions.revoke(&s);
    }
}

pub struct Knobs {
    pub quiet: bool,
    pub poll: u64,
    pub recheck: u64,
}

pub const KNOBS: Knobs = Knobs {
    quiet: false,
    poll: 20,
    recheck: 60_000,
};

pub fn http(clock: &Arc<AtomicU64>, k: &Knobs) -> Config {
    let c = clock.clone();
    Config {
        public_origin: Some(PublicOrigin::parse(APP).unwrap()),
        wall_clock: Arc::new(move || c.load(SeqCst)),
        session_poll: Duration::from_millis(k.poll),
        session_recheck: Duration::from_millis(k.recheck),
        ..config()
    }
}

pub async fn serve(auth: Arc<dyn Authenticator>, cfg: Config, fake: Arc<Fake>) -> SocketAddr {
    let source = Arc::new(SharedServer::new(Server::assemble().with_live(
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
    let live = LiveConfig {
        live_poll: Duration::from_millis(20),
        ..LiveConfig::default()
    };
    let submitter: Arc<dyn Submitter> = fake;
    let source: Arc<dyn LiveSource> = source;
    let (router, _timer) = live_router(auth, submitter, source, cfg, live);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    addr
}

pub async fn env(k: &Knobs) -> Env {
    let rows = Arc::new(Rows::default());
    rows.0.lock().unwrap().insert(
        rows.name(SID),
        SessionRecord::new("ws_1", "person:per_a", START, START),
    );
    let clock = Arc::new(AtomicU64::new(START));
    let c = clock.clone();
    let sessions =
        SessionAuthenticator::new(rows.clone(), Arc::new(move || c.load(SeqCst)), LIMITS);
    let auth = Arc::new(Mixed {
        sessions,
        bearer_exp: AtomicU64::new(0),
        quiet: k.quiet.then(RevocationBus::new),
        actives: AtomicUsize::new(0),
    });
    let fake = Fake::ok();
    let addr = serve(auth.clone(), http(&clock, k), fake.clone()).await;
    Env {
        addr,
        auth,
        rows,
        clock,
        fake,
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Sock {
    Submit,
    Live,
}

pub const BOTH: [Sock; 2] = [Sock::Submit, Sock::Live];

/// Connects and reads nothing: what the server sends first, if anything, is for the test to read.
pub async fn open_bare(
    addr: SocketAddr,
    sock: Sock,
    headers: &[(&str, &str)],
) -> Result<Ws, String> {
    let path = match sock {
        Sock::Submit => "/v1/ws",
        Sock::Live => "/v1/live/file_a",
    };
    let mut req = format!("ws://{addr}{path}").into_client_request().unwrap();
    for (name, value) in headers {
        req.headers_mut().insert(
            tokio_tungstenite::tungstenite::http::HeaderName::try_from(*name).unwrap(),
            value.parse().unwrap(),
        );
    }
    let (ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ws)
}

pub async fn open(addr: SocketAddr, sock: Sock, headers: &[(&str, &str)]) -> Result<Ws, String> {
    let mut ws = open_bare(addr, sock, headers).await?;
    if matches!(sock, Sock::Live) {
        // The live socket greets first.
        let Some(Ok(Message::Text(hello))) = ws.next().await else {
            panic!("no greeting");
        };
        assert!(hello.as_str().contains("subscribed"), "{hello}");
    }
    Ok(ws)
}

pub fn page() -> [(&'static str, &'static str); 2] {
    [("cookie", COOKIE), ("origin", APP)]
}

pub async fn by_cookie(e: &Env, sock: Sock) -> Ws {
    open(e.addr, sock, &page()).await.unwrap()
}

pub async fn by_bearer(e: &Env, sock: Sock) -> Ws {
    let header = format!("Bearer {TOKEN}");
    open(e.addr, sock, &[("authorization", &header)])
        .await
        .unwrap()
}

/// The text frames the server sends within `wait` and the close frame that ends them, if one came: its code and its
/// reason. The close is `None` when the server sent none in that time.
pub async fn frames_until_close(
    ws: &mut Ws,
    wait: Duration,
) -> (Vec<String>, Option<(u16, String)>) {
    let end = tokio::time::Instant::now() + wait;
    let mut texts = Vec::new();
    loop {
        match tokio::time::timeout_at(end, ws.next()).await {
            Err(_) => return (texts, None),
            Ok(Some(Ok(Message::Close(Some(f))))) => {
                return (texts, Some((f.code.into(), f.reason.to_string())));
            }
            Ok(Some(Ok(Message::Close(None))) | None | Some(Err(_))) => {
                return (texts, Some((0, "closed with no frame".into())));
            }
            Ok(Some(Ok(Message::Text(t)))) => texts.push(t.as_str().to_owned()),
            Ok(Some(Ok(_))) => {}
        }
    }
}

/// The close frame the server sends within `wait`: its code and its reason. `None` when it sent none in that time.
pub async fn closed_within(ws: &mut Ws, wait: Duration) -> Option<(u16, String)> {
    frames_until_close(ws, wait).await.1
}

pub const ENDED: (u16, &str) = (4401, "session_ended");

pub fn ends(got: Option<(u16, String)>, want: (u16, &str)) {
    assert_eq!(got, Some((want.0, want.1.to_owned())));
}

/// Long enough for a socket to make its first look at its session, which it makes as soon as it is open.
pub async fn settle() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}

/// A poll of these tests is 20 ms; a revocation that reaches a socket through the bus is seen in the next one, and a
/// few hundred milliseconds is what a loaded machine needs to run the socket task.
pub const A_POLL: Duration = Duration::from_millis(400);
pub const SOON: Duration = Duration::from_millis(1_500);
pub const NOT_YET: Duration = Duration::from_millis(250);

/// What a client of each socket sends that is no ping and no work of its own: an op over `/v1/ws`, a `subscribe`
/// (refused before a marker, which is still a request) over `/v1/live`.
pub async fn request(ws: &mut Ws, sock: Sock) {
    let text = match sock {
        Sock::Submit => {
            serde_json::json!({"id": "1", "tool": "paint", "file": "file_a", "ops": [add("k", "a")]})
        }
        Sock::Live => serde_json::json!({"type": "subscribe", "id": "1", "room": "file_a"}),
    };
    ws.send(Message::text(text.to_string())).await.unwrap();
    let Some(Ok(Message::Text(_))) = ws.next().await else {
        panic!("{sock:?}: no reply to a request");
    };
}

/// What a client sends to show it is there: a ping of the protocol over `/v1/ws`, the JSON ping over `/v1/live`.
pub async fn ping(ws: &mut Ws, sock: Sock) {
    match sock {
        Sock::Submit => ws.send(Message::Ping(vec![1].into())).await.unwrap(),
        Sock::Live => ws.send(Message::text(r#"{"type":"ping"}"#)).await.unwrap(),
    }
}

/// What a client sends that the server answers with an error and never carries out: text that is no message and, over
/// `/v1/ws`, a binary frame. Reads the answers.
pub async fn junk(ws: &mut Ws, sock: Sock) {
    ws.send(Message::text("this is not a message"))
        .await
        .unwrap();
    let mut answers = 1;
    if matches!(sock, Sock::Submit) {
        ws.send(Message::Binary(vec![0, 1, 2].into()))
            .await
            .unwrap();
        answers = 2;
    }
    for _ in 0..answers {
        let Some(Ok(Message::Text(_))) = ws.next().await else {
            panic!("{sock:?}: no answer to junk");
        };
    }
}
