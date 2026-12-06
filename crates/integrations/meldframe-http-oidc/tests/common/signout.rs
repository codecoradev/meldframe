//! The sign-out routes beside the sign-in routes of `signin.rs`: the same store, client, clock and log, the sign-out
//! router called in process for what a page sends, and the same router on a real socket on loopback for what the
//! provider sends (the fake posts to a registered address, so it needs one before it starts).
#![allow(dead_code)]

use super::WEB;
use super::signin::{Browser, Out, Setup, World, start_over};
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, header};
use meldframe_http_oidc::{
    AuthLog, BACKCHANNEL_PATH, LOGOUT_PATH, MemoryLog, SignOutConfig, SignOutRoutes,
};
use meldframe_identity::{IdentityStore, MemoryIdentity, SessionName};
use meldframe_identity_pg::{AuthEvent, EventKind};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;
use tower::ServiceExt;

/// The address the provider's calls seem to come from when they are made in process.
pub const PROVIDER: &str = "10.0.0.9:5000";

pub struct Rig<S = MemoryIdentity, L = MemoryLog> {
    pub w: World<S, L>,
    pub routes: SignOutRoutes<S>,
    pub router: Router,
    pub addr: SocketAddr,
    server: JoinHandle<()>,
}

impl<S, L> Drop for Rig<S, L> {
    fn drop(&mut self) {
        self.server.abort();
    }
}

pub async fn rig() -> Rig {
    rig_with(Setup::open(), SignOutConfig::default()).await
}

pub async fn rig_with(setup: Setup, config: SignOutConfig) -> Rig {
    rig_over(setup, config, MemoryIdentity::new(), MemoryLog::new()).await
}

/// Both sets of routes over a store and a log of the caller's, the sign-out router also on a socket that the fake
/// provider has as the back-channel address of the web client.
pub async fn rig_over<S, L>(setup: Setup, config: SignOutConfig, store: S, log: L) -> Rig<S, L>
where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let addr = listener.local_addr().expect("an address");
    let uri = format!("http://{addr}{BACKCHANNEL_PATH}");
    let inner = setup.fake;
    let setup = Setup {
        fake: Box::new(move |settings| {
            let mut settings = inner(settings);
            settings.clients = settings
                .clients
                .into_iter()
                .map(|c| {
                    if c.id == WEB {
                        c.backchannel_logout(&uri)
                    } else {
                        c
                    }
                })
                .collect();
            settings
        }),
        ..setup
    };
    let w = start_over(setup, store, log).await;
    let routes = SignOutRoutes::new(&w.routes, config).expect("the sign-out routes are made");
    let router = routes.router();
    let app = router.clone();
    let server = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    Rig {
        w,
        routes,
        router,
        addr,
        server,
    }
}

impl<S: IdentityStore + Send + 'static, L: AuthLog> Rig<S, L> {
    /// A request to the sign-out router in process.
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

    /// What a page sends to sign out: the browser's cookies, this server's `Origin`, and `body` as JSON when it has one.
    pub fn logout_request(&self, b: &Browser, body: &str) -> Request<Body> {
        let origin = self.w.public.as_str();
        let mut headers = vec![("origin", origin)];
        if !body.is_empty() {
            headers.push(("content-type", "application/json"));
        }
        with_body(b.request("POST", LOGOUT_PATH, &headers), body.as_bytes())
    }

    /// The page signs out, and the browser keeps what the answer says of its cookies.
    pub async fn logout(&self, b: &mut Browser, body: &str) -> Out {
        let out = self.send(self.logout_request(b, body)).await;
        b.keep(&out);
        out
    }

    /// What the provider sends: a form with the field `logout_token`.
    pub fn provider_request(&self, token: &str) -> Request<Body> {
        let body = serde_urlencoded::to_string([("logout_token", token)]).unwrap();
        self.provider_raw("application/x-www-form-urlencoded", body.into_bytes())
    }

    /// The provider's address with a body and a media type of the test's choosing.
    pub fn provider_raw(&self, media: &str, body: Vec<u8>) -> Request<Body> {
        let mut req = Request::builder()
            .method("POST")
            .uri(BACKCHANNEL_PATH)
            .header(header::CONTENT_TYPE, media)
            .header(header::CONTENT_LENGTH, body.len())
            .body(Body::from(body))
            .unwrap();
        req.extensions_mut()
            .insert(ConnectInfo(PROVIDER.parse::<SocketAddr>().unwrap()));
        req
    }

    /// The provider ends the sign-ins of its scripted person at its end-session page, as it does when the person signs
    /// out there: it delivers a logout token to the socket for each sign-in. The deliveries' statuses.
    pub async fn end_at_provider(&self) -> Vec<Option<u16>> {
        let before = self.w.idp.control().deliveries().len();
        let url = format!("{}/end-session?client_id={WEB}", self.w.idp.issuer());
        let reply =
            meldframe_fake_idp::request("GET", &url, &[], b"", std::time::Duration::from_secs(5))
                .await
                .expect("the provider answers");
        assert_eq!(reply.status, 200, "{}", reply.text());
        self.w.idp.control().deliveries()[before..]
            .iter()
            .map(|d| d.status)
            .collect()
    }

    /// Whether the session of this cookie is live, by the authenticator that the routes build.
    pub async fn live(&self, cookie: &str) -> bool {
        self.w.who(cookie).await.is_some()
    }

    /// The `sid` the provider gave the sign-in of this session.
    pub fn sid_of(&self, cookie: &str) -> Option<String> {
        let name = SessionName::of(cookie);
        let now = self.w.time.now() * 1000;
        let limits = meldframe_auth::SessionLimits::default();
        let found = self
            .w
            .store
            .lock()
            .unwrap()
            .find_session(&name, now, &limits);
        found.unwrap().expect("a live session").idp_sid
    }
}

impl<S: IdentityStore + Send + 'static> Rig<S, MemoryLog> {
    /// The rows of the auth log of this kind, oldest first.
    pub fn rows(&self, kind: EventKind) -> Vec<AuthEvent> {
        self.w
            .log
            .events()
            .into_iter()
            .filter(|e| e.kind == kind)
            .collect()
    }

    /// The codes of the rows of this kind.
    pub fn codes(&self, kind: EventKind) -> Vec<String> {
        self.rows(kind).into_iter().map(|e| e.code).collect()
    }
}

/// The same request with a body and its length.
pub fn with_body(req: Request<Body>, body: &[u8]) -> Request<Body> {
    let (mut parts, _) = req.into_parts();
    parts
        .headers
        .insert(header::CONTENT_LENGTH, body.len().into());
    Request::from_parts(parts, Body::from(body.to_vec()))
}

/// Makes the store fail every call until [`heal`]: a thread panics holding the lock.
pub fn poison<T: Send + 'static>(m: &Arc<Mutex<T>>) {
    let m = m.clone();
    let _ = std::thread::spawn(move || {
        let _held = m.lock().unwrap();
        panic!("poisoning the store on purpose");
    })
    .join();
}

/// The store answers again.
pub fn heal<T>(m: &Arc<Mutex<T>>) {
    m.clear_poison();
}
