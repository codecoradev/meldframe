//! The sign-in routes in process: the router called with tower, a browser that keeps cookies, the fake provider behind
//! it and a store in memory. No socket carries a request to the routes; the provider's own pages are real sockets.
#![allow(dead_code)]

use super::{SECRET, Time, WEB};
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Request, header};
use meldframe_auth::{Authenticator, Credential, PublicOrigin};
use meldframe_fake_idp::{Client, FakeIdp, Settings as FakeSettings, request};
use meldframe_http_oidc::{
    AuthLog, Entropy, EntropyError, MemoryLog, OidcClient, Settings, SignInConfig, SignInRoutes,
};
use meldframe_identity::{IdentityStore, MemoryIdentity, SignupPolicy, Subject};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;

pub const PUBLIC: &str = "https://meldframe.example";
pub const LOGIN: &str = "/v1/auth/login";
pub const CALLBACK: &str = "/v1/auth/callback";
pub const PERSON: &str = "gh_person_1";

/// Random bytes that differ on every draw and are the same on every run.
#[derive(Debug, Default)]
pub struct Counter(AtomicU64);

impl Entropy for Counter {
    fn fill(&self, out: &mut [u8]) -> Result<(), EntropyError> {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        let mut x = n
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(0x1234_5678_9ABC_DEF1)
            | 1;
        for byte in out {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *byte = (x >> 24) as u8;
        }
        Ok(())
    }
}

/// A source that never gives bytes.
#[derive(Debug)]
pub struct Dry;

impl Entropy for Dry {
    fn fill(&self, _: &mut [u8]) -> Result<(), EntropyError> {
        Err(EntropyError)
    }
}

pub struct World<S = MemoryIdentity, L = MemoryLog> {
    pub idp: FakeIdp,
    pub time: Time,
    pub store: Arc<Mutex<S>>,
    pub log: Arc<L>,
    pub routes: SignInRoutes<S>,
    pub router: Router,
    pub client: OidcClient,
    pub public: PublicOrigin,
}

/// What a test may change before the routes are made.
pub struct Setup {
    pub public: &'static str,
    pub signup: SignupPolicy,
    pub config: Box<dyn FnOnce(&mut SignInConfig)>,
    pub fake: Box<dyn FnOnce(FakeSettings) -> FakeSettings>,
}

impl Setup {
    pub fn new(signup: SignupPolicy) -> Self {
        Setup {
            public: PUBLIC,
            signup,
            config: Box::new(|_| {}),
            fake: Box::new(|s| s),
        }
    }
    pub fn open() -> Self {
        Setup::new(SignupPolicy::Open { max_people: 20 })
    }
    pub fn public(mut self, public: &'static str) -> Self {
        self.public = public;
        self
    }
    pub fn config(mut self, f: impl FnOnce(&mut SignInConfig) + 'static) -> Self {
        self.config = Box::new(f);
        self
    }
    pub fn fake(mut self, f: impl FnOnce(FakeSettings) -> FakeSettings + 'static) -> Self {
        self.fake = Box::new(f);
        self
    }
}

pub async fn world() -> World {
    start(Setup::open()).await
}

pub async fn start(setup: Setup) -> World {
    start_over(setup, MemoryIdentity::new(), MemoryLog::new()).await
}

/// The routes over a store and a log of the caller's.
pub async fn start_over<S, L>(setup: Setup, store: S, log: L) -> World<S, L>
where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let time = Time::at(super::NOW);
    let public = PublicOrigin::parse(setup.public).expect("a public origin");
    let redirect = format!("{}{CALLBACK}", public.as_str());
    let web = Client::confidential(WEB, SECRET).redirect(&redirect);
    let mut settings = FakeSettings::new(vec![web]);
    settings.clock = time.fake();
    let idp = FakeIdp::start((setup.fake)(settings))
        .await
        .expect("a fake");
    let oidc = Settings::new(idp.issuer(), WEB, SECRET, &redirect)
        .expect("good settings")
        .timeout(Duration::from_millis(1500))
        .expect("a limit");
    let client = OidcClient::new(oidc, time.clock()).expect("a client");
    let mut config = SignInConfig::new(public.clone(), setup.signup);
    let clock = time.clone();
    config.wall_clock = Arc::new(move || clock.now() * 1000);
    config.entropy = Arc::new(Counter::default());
    (setup.config)(&mut config);
    let store = Arc::new(Mutex::new(store));
    let log = Arc::new(log);
    let log_dyn: Arc<dyn AuthLog> = log.clone();
    let routes = SignInRoutes::new(config, client.clone(), store.clone(), log_dyn)
        .expect("the routes are made");
    let router = routes.router();
    World {
        idp,
        time,
        store,
        log,
        routes,
        router,
        client,
        public,
    }
}

impl<S: IdentityStore + Send + 'static, L: AuthLog> World<S, L> {
    pub fn allow(&self, sub: &str) {
        let subject = Subject::new(self.idp.issuer(), sub).unwrap();
        self.store.lock().unwrap().allow_subject(&subject).unwrap();
    }

    pub async fn send(&self, req: Request<Body>) -> Out {
        let response = self.router.clone().oneshot(req).await.expect("a response");
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, 1 << 20).await.expect("a body");
        Out {
            status: parts.status.as_u16(),
            headers: parts.headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    /// The session of a cookie value, as the authenticator of the routes reads it.
    pub async fn who(&self, cookie: &str) -> Option<meldframe_principal::Principal> {
        let auth = self.routes.authenticator();
        auth.authenticate(Credential::cookie(cookie))
            .await
            .ok()
            .map(|identity| identity.into_principal())
    }

    /// The path and query of an absolute address the provider sent the browser to.
    pub fn target_of(url: &str) -> String {
        let rest = url.split_once("://").expect("an absolute address").1;
        format!("/{}", rest.split_once('/').expect("a path").1)
    }

    /// The browser follows the provider's authorization URL: the path and query of the callback it comes back to.
    pub async fn authorize(&self, url: &str) -> String {
        let reply = request("GET", url, &[], b"", Duration::from_secs(5))
            .await
            .expect("the provider answers");
        assert_eq!(reply.status, 302, "{}", reply.text());
        Self::target_of(reply.header("location").expect("a Location"))
    }
}

pub struct Out {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: String,
}

impl Out {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }
    pub fn location(&self) -> &str {
        self.header("location").expect("a Location")
    }
    pub fn set_cookies(&self) -> Vec<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_owned())
            .collect()
    }
    /// The `Set-Cookie` line of the cookie `name`.
    pub fn cookie(&self, name: &str) -> Option<String> {
        let start = format!("{name}=");
        self.set_cookies()
            .into_iter()
            .find(|c| c.starts_with(&start))
    }
    /// Where a failed sign-in sent the browser: the `login_error` code.
    pub fn login_error(&self) -> Option<String> {
        assert_eq!(
            self.status, 303,
            "a redirect, got {} {}",
            self.status, self.body
        );
        self.location()
            .strip_prefix("/?login_error=")
            .map(str::to_owned)
    }
}

/// A browser: a cookie jar and an address.
pub struct Browser {
    pub jar: BTreeMap<String, String>,
    pub addr: SocketAddr,
}

impl Browser {
    pub fn new() -> Self {
        Browser::at("10.0.0.7:4000")
    }
    pub fn at(addr: &str) -> Self {
        Browser {
            jar: BTreeMap::new(),
            addr: addr.parse().unwrap(),
        }
    }

    pub fn request(&self, method: &str, target: &str, headers: &[(&str, &str)]) -> Request<Body> {
        let mut req = Request::builder().method(method).uri(target);
        if !self.jar.is_empty() {
            let cookie: Vec<String> = self.jar.iter().map(|(k, v)| format!("{k}={v}")).collect();
            req = req.header(header::COOKIE, cookie.join("; "));
        }
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        let mut req = req.body(Body::empty()).unwrap();
        req.extensions_mut().insert(ConnectInfo(self.addr));
        req
    }

    /// What the browser does with the cookies of an answer.
    pub fn keep(&mut self, out: &Out) {
        for line in out.set_cookies() {
            let (pair, attrs) = line.split_once("; ").unwrap_or((&line, ""));
            let (name, value) = pair.split_once('=').unwrap();
            if attrs.contains("Max-Age=0") {
                self.jar.remove(name);
            } else {
                self.jar.insert(name.to_owned(), value.to_owned());
            }
        }
    }

    pub async fn send<S: IdentityStore + Send + 'static, L: AuthLog>(
        &mut self,
        w: &World<S, L>,
        req: Request<Body>,
    ) -> Out {
        let out = w.send(req).await;
        self.keep(&out);
        out
    }

    pub async fn get<S: IdentityStore + Send + 'static, L: AuthLog>(
        &mut self,
        w: &World<S, L>,
        target: &str,
    ) -> Out {
        let req = self.request("GET", target, &[]);
        self.send(w, req).await
    }

    pub async fn post<S: IdentityStore + Send + 'static, L: AuthLog>(
        &mut self,
        w: &World<S, L>,
        target: &str,
    ) -> Out {
        let req = self.request("POST", target, &[("origin", w.public.as_str())]);
        self.send(w, req).await
    }

    /// The value of a cookie the browser holds.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.jar.get(name).map(String::as_str)
    }

    pub fn session<S: IdentityStore + Send + 'static, L: AuthLog>(
        &self,
        w: &World<S, L>,
    ) -> Option<String> {
        self.cookie(w.public.session_cookie()).map(str::to_owned)
    }

    /// The login up to the provider's page: the address the browser is sent to.
    pub async fn begin<S: IdentityStore + Send + 'static, L: AuthLog>(
        &mut self,
        w: &World<S, L>,
        target: &str,
    ) -> String {
        let out = self.get(w, target).await;
        assert_eq!(out.status, 303, "{}", out.body);
        out.location().to_owned()
    }

    /// A whole login from the link to the callback: the answer of the callback.
    pub async fn sign_in<S: IdentityStore + Send + 'static, L: AuthLog>(
        &mut self,
        w: &World<S, L>,
    ) -> Out {
        self.sign_in_to(w, LOGIN).await
    }

    pub async fn sign_in_to<S: IdentityStore + Send + 'static, L: AuthLog>(
        &mut self,
        w: &World<S, L>,
        target: &str,
    ) -> Out {
        let url = self.begin(w, target).await;
        let back = w.authorize(&url).await;
        self.get(w, &back).await
    }
}

/// The pairs of the query of a target.
pub fn pairs(target: &str) -> Vec<(String, String)> {
    let query = target.split_once('?').map_or("", |(_, q)| q);
    serde_urlencoded::from_str(query).unwrap()
}

/// The path of a target with these pairs as its query.
pub fn with_pairs(target: &str, pairs: &[(String, String)]) -> String {
    let path = target.split_once('?').map_or(target, |(p, _)| p);
    format!("{path}?{}", serde_urlencoded::to_string(pairs).unwrap())
}

/// The value of a parameter of a target.
pub fn param(target: &str, name: &str) -> String {
    pairs(target)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("no {name} in {target}"))
}

/// The target with the first parameter `name` set to `value`.
pub fn set_param(target: &str, name: &str, value: &str) -> String {
    let mut all = pairs(target);
    all.iter_mut()
        .find(|(n, _)| n == name)
        .expect("the parameter")
        .1 = value.to_owned();
    with_pairs(target, &all)
}

/// The target without the parameter `name`.
pub fn drop_param(target: &str, name: &str) -> String {
    let all: Vec<_> = pairs(target)
        .into_iter()
        .filter(|(n, _)| n != name)
        .collect();
    with_pairs(target, &all)
}

/// The target with one more parameter, which makes a repeat when the name is there already.
pub fn add_param(target: &str, name: &str, value: &str) -> String {
    let mut all = pairs(target);
    all.push((name.to_owned(), value.to_owned()));
    with_pairs(target, &all)
}
