//! Shared helpers: a fake submitter that records calls, a real server behind the same trait, a request builder.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use axum::{Router, body::Body, http::Request};
use meldframe_host::{Accepted, Op, Principal};
use meldframe_http::{
    AuthError, AuthFuture, Authenticator, Config, Credential, DevTokens, Failure, Guard, Identity,
    PublicOrigin, Rate, Submitter, router,
};
use meldframe_protocol::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const TOKEN: &str = "dev-token-alpha-1";
pub const OTHER: &str = "dev-token-beta-02";

pub fn tokens() -> Arc<dyn Authenticator> {
    Arc::new(
        DevTokens::parse(&format!("{TOKEN}:ws_1:agent:alpha,{OTHER}:ws_2:agent:beta")).unwrap(),
    )
}

/// The provider's reason for an outage: it names a host, so a test can see that it never reaches a caller.
pub const WHY: &str = "jwks at 10.0.0.7 timed out";

/// Answers [`AuthError::Unavailable`] while `down` is set, and the principal of [`TOKEN`] otherwise.
pub struct Flaky {
    pub down: AtomicBool,
}

impl Flaky {
    pub fn new(down: bool) -> Arc<Flaky> {
        Arc::new(Flaky {
            down: AtomicBool::new(down),
        })
    }
}

impl Authenticator for Flaky {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        let answer = if self.down.load(Ordering::SeqCst) {
            Err(AuthError::Unavailable(WHY.into()))
        } else if credential.as_bearer() == Some(TOKEN) {
            Ok(Identity::new(Principal::new("ws_1", "agent:alpha")))
        } else {
            Err(AuthError::Unauthenticated)
        };
        Box::pin(std::future::ready(answer))
    }
}

/// Answers [`TOKEN`] after it has given the executor a turn, as a provider over the network does.
pub struct Later;

impl Authenticator for Later {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            match credential.as_bearer() {
                Some(TOKEN) => Ok(Identity::new(Principal::new("ws_1", "agent:alpha"))),
                _ => Err(AuthError::Unauthenticated),
            }
        })
    }
}

/// The origin of the page the tests serve, and the value of the session cookie [`Jar`] knows.
pub const APP: &str = "https://app.example.com";
pub const SID: &str = "sid-alpha-0123456789";
/// The cookie header of a person whose session [`Jar`] knows, and the origin of another site.
pub const COOKIE: &str = "__Host-mf_sid=sid-alpha-0123456789";
pub const EVIL: &str = "https://evil.example";

/// Takes [`TOKEN`] as a bearer token and [`SID`] as a session cookie, both as the principal of `agent:alpha`, and
/// keeps which kind of credential it was asked about, in order: what a route handed it, and nothing when a route
/// refused the request before asking.
#[derive(Default)]
pub struct Jar {
    asked: Mutex<Vec<&'static str>>,
}

impl Jar {
    pub fn new() -> Arc<Jar> {
        Arc::default()
    }

    /// The kinds asked about since the last call, `"bearer"` or `"cookie"`.
    pub fn asked(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

impl Authenticator for Jar {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        let (kind, good) = match (credential.as_bearer(), credential.as_cookie()) {
            (Some(token), _) => ("bearer", token == TOKEN),
            (_, Some(value)) => ("cookie", value == SID),
            _ => ("other", false),
        };
        self.asked.lock().unwrap().push(kind);
        let answer = good
            .then(|| Identity::new(Principal::new("ws_1", "agent:alpha")))
            .ok_or(AuthError::Unauthenticated);
        Box::pin(std::future::ready(answer))
    }
}

/// `config()` for a server whose page is [`APP`], so a session cookie is accepted at all.
pub fn with_page() -> Config {
    Config {
        public_origin: Some(PublicOrigin::parse(APP).unwrap()),
        ..config()
    }
}

/// Never answers: the provider accepted the call and went quiet.
pub struct Silent;

impl Authenticator for Silent {
    fn authenticate<'a>(&'a self, _: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(std::future::pending())
    }
}

/// `config()` with a call time limit short enough for a test to wait it out: it bounds the wait for the authenticator too.
pub fn quick() -> Config {
    Config {
        timeout: Duration::from_millis(150),
        ..config()
    }
}

/// Runs `f` and fails the test, instead of hanging it, when it takes longer than any limit of the server allows.
pub async fn within<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), f)
        .await
        .expect("the route hung: nothing bounded the wait for the authenticator")
}

/// Counts calls and returns what it was told to; may sleep or panic to model a slow or broken store.
pub struct Fake {
    pub calls: AtomicUsize,
    pub reply: Mutex<Result<Vec<Accepted>, Failure>>,
    pub delay_ms: AtomicU64,
    pub panics: bool,
}

impl Fake {
    pub fn ok() -> Arc<Fake> {
        Arc::new(Fake {
            calls: AtomicUsize::new(0),
            reply: Mutex::new(Ok(vec![Accepted {
                seq: 1,
                written: true,
            }])),
            delay_ms: AtomicU64::new(0),
            panics: false,
        })
    }
    pub fn failing(f: Failure) -> Arc<Fake> {
        Arc::new(Fake {
            reply: Mutex::new(Err(f)),
            ..Arc::into_inner(Fake::ok()).unwrap()
        })
    }
    pub fn slow(delay: Duration) -> Arc<Fake> {
        let f = Fake::ok();
        f.set_delay(delay);
        f
    }
    pub fn set_delay(&self, d: Duration) {
        self.delay_ms
            .store(u64::try_from(d.as_millis()).unwrap(), Ordering::SeqCst);
    }
    pub fn broken() -> Arc<Fake> {
        Arc::new(Fake {
            panics: true,
            ..Arc::into_inner(Fake::ok()).unwrap()
        })
    }
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Submitter for Fake {
    fn submit(
        &self,
        _: &str,
        _: &str,
        _: &Principal,
        _: Vec<Op>,
    ) -> Result<Vec<Accepted>, Failure> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(self.delay_ms.load(Ordering::SeqCst)));
        assert!(!(self.panics && n == 0), "the store blew up");
        self.reply.lock().unwrap().clone()
    }
    fn submit_atomic(
        &self,
        tool: &str,
        file: &str,
        who: &Principal,
        ops: Vec<Op>,
        _guards: Vec<Guard>,
    ) -> Result<Vec<Accepted>, Failure> {
        self.submit(tool, file, who, ops)
    }
}

/// A clock the test moves by hand, in milliseconds.
pub fn manual_clock() -> (Arc<AtomicU64>, Arc<dyn Fn() -> u64 + Send + Sync>) {
    let t = Arc::new(AtomicU64::new(1_000));
    let t2 = t.clone();
    (t, Arc::new(move || t2.load(Ordering::SeqCst)))
}

pub fn config() -> Config {
    Config {
        per_client: Rate {
            burst: 1000,
            per_second: 1000,
        },
        per_principal: Rate {
            burst: 1000,
            per_second: 1000,
        },
        ..Config::default()
    }
}

pub fn app(s: Arc<dyn Submitter>, c: Config) -> Router {
    router(tokens(), s, c)
}

pub fn add(key: &str, id: &str) -> serde_json::Value {
    let node = serde_json::from_value(serde_json::json!({"id": id, "type": "frame"})).unwrap();
    let command = Command::AddNode { node, index: None };
    serde_json::json!({"key": key, "command": serde_json::to_value(command).unwrap()})
}

pub fn body(ops: Vec<serde_json::Value>) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "ops": ops })).unwrap()
}

pub fn post(tool: &str, token: Option<&str>, payload: Vec<u8>) -> Request<Body> {
    let mut r = Request::post(format!("/v1/files/file_a/tools/{tool}"))
        .header("content-type", "application/json");
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    r.body(Body::from(payload)).unwrap()
}

pub async fn json(res: axum::response::Response) -> (u16, serde_json::Value) {
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}
