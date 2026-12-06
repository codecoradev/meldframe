//! Signing out ends the sockets (ADR-0022, slice 12): a person signs in through the fake provider, opens `/v1/ws` and
//! `/v1/live` with the session cookie, and then signs out, signs out everywhere or has the provider say that their
//! sign-in ended (back-channel logout); the sockets of the sessions that end close with 4401 `session_ended` within one
//! poll, and the sockets of every other session stay open. One router holds the sign-in routes, the sign-out routes and
//! the socket routes, on a real listener; the browser is `reqwest` with its cookies held by hand.

mod http_common;
mod session_world;

use http_common::{APP, Fake, config};
use meldframe_fake_idp::{Client, FakeIdp, Fault, Settings as FakeSettings, request};
use meldframe_http::live::{LiveConfig, LiveSource, live_router};
use meldframe_http::{Authenticator, PublicOrigin, SessionLimits, Submitter};
use meldframe_http_oidc::{
    AuthLog, MemoryLog, OidcClient, Settings, SignInConfig, SignInRoutes, SignOutConfig,
    SignOutRoutes, SystemClock,
};
use meldframe_identity::{IdentityStore, MemoryIdentity, SessionName, SignupPolicy};
use meldframe_server::{Server, SharedServer};
use session_world::*;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WEB: &str = "mf_web_client";
const SECRET: &str = "a-secret-of-the-test-web-client";
const SUB: &str = "gh_person_1";

struct World {
    addr: SocketAddr,
    idp: FakeIdp,
    http: reqwest::Client,
    store: Arc<Mutex<MemoryIdentity>>,
}

async fn world() -> World {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let redirect = format!("{APP}/v1/auth/callback");
    let web = Client::confidential(WEB, SECRET)
        .redirect(&redirect)
        .backchannel_logout(&format!("http://{addr}/v1/auth/backchannel-logout"));
    let idp = FakeIdp::start(FakeSettings::new(vec![web])).await.unwrap();
    let settings = Settings::new(idp.issuer(), WEB, SECRET, &redirect)
        .unwrap()
        .timeout(Duration::from_millis(3000))
        .unwrap();
    let client = OidcClient::new(settings, Arc::new(SystemClock)).unwrap();
    let public = PublicOrigin::parse(APP).unwrap();
    let signin = SignInConfig::new(public.clone(), SignupPolicy::Open { max_people: 20 });
    let store = Arc::new(Mutex::new(MemoryIdentity::new()));
    let log: Arc<dyn AuthLog> = Arc::new(MemoryLog::new());
    let routes = SignInRoutes::new(signin, client, store.clone(), log).unwrap();
    let signout = SignOutRoutes::new(&routes, SignOutConfig::default()).unwrap();

    let auth: Arc<dyn Authenticator> = routes.authenticator();
    let submitter: Arc<dyn Submitter> = Fake::ok();
    let source: Arc<dyn LiveSource> = Arc::new(SharedServer::new(Server::assemble().with_live(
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
    let cfg = meldframe_http::Config {
        public_origin: Some(public),
        session_poll: Duration::from_millis(20),
        ..config()
    };
    let live = LiveConfig {
        live_poll: Duration::from_millis(20),
        ..LiveConfig::default()
    };
    let (sockets, _timer) = live_router(auth, submitter, source, cfg, live);
    let router = sockets.merge(routes.router()).merge(signout.router());
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .unwrap();
    World {
        addr,
        idp,
        http,
        store,
    }
}

/// The value of the cookie `name` in the `Set-Cookie` lines of an answer, when it is set and not cleared.
fn cookie_of(response: &reqwest::Response, name: &str) -> Option<String> {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|line| {
            let (pair, attrs) = line.split_once("; ")?;
            let value = pair.strip_prefix(&format!("{name}="))?;
            (!attrs.contains("Max-Age=0")).then(|| value.to_owned())
        })
}

impl World {
    /// A whole sign-in as a browser does it: the session cookie value.
    async fn sign_in(&self) -> String {
        let base = format!("http://{}", self.addr);
        let begun = self
            .http
            .get(format!("{base}/v1/auth/login"))
            .send()
            .await
            .unwrap();
        assert_eq!(begun.status(), 303);
        let login = cookie_of(&begun, "__Host-mf_login").expect("a login cookie");
        let authorize = begun.headers()["location"].to_str().unwrap().to_owned();
        let at_provider = request("GET", &authorize, &[], b"", Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(at_provider.status, 302, "{}", at_provider.text());
        let back = at_provider.header("location").unwrap().to_owned();
        let target = back.strip_prefix(APP).expect("back to the page");
        let done = self
            .http
            .get(format!("{base}{target}"))
            .header("cookie", format!("__Host-mf_login={login}"))
            .send()
            .await
            .unwrap();
        assert_eq!(done.status(), 303);
        cookie_of(&done, "__Host-mf_sid").expect("a session cookie")
    }

    async fn socket(&self, cookie: &str, sock: Sock) -> Ws {
        let cookie = format!("__Host-mf_sid={cookie}");
        open(self.addr, sock, &[("cookie", &cookie), ("origin", APP)])
            .await
            .expect("the socket opens for a signed-in person")
    }

    /// The `sid` the provider gave the sign-in of a session, read from the store behind the routes: the page cannot
    /// read it, and a token for it is what the provider sends.
    fn sid_of(&self, cookie: &str) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let found = self.store.lock().unwrap().find_session(
            &SessionName::of(cookie),
            now,
            &SessionLimits::default(),
        );
        found
            .unwrap()
            .expect("a live session")
            .idp_sid
            .expect("a sid")
    }

    /// A page's sign-out: the status.
    async fn logout(&self, cookie: &str, body: &str) -> u16 {
        let mut req = self
            .http
            .post(format!("http://{}/v1/session/logout", self.addr))
            .header("cookie", format!("__Host-mf_sid={cookie}"))
            .header("origin", APP);
        if !body.is_empty() {
            req = req
                .header("content-type", "application/json")
                .body(body.to_owned());
        }
        req.send().await.unwrap().status().as_u16()
    }
}

#[tokio::test]
async fn signing_out_closes_the_sockets_of_that_session_and_no_others() {
    let w = world().await;
    for sock in BOTH {
        let (mine, theirs) = (w.sign_in().await, w.sign_in().await);
        let mut a = w.socket(&mine, sock).await;
        let mut b = w.socket(&theirs, sock).await;
        assert_eq!(
            closed_within(&mut a, NOT_YET).await,
            None,
            "{sock:?}: nothing is wrong yet"
        );

        assert_eq!(w.logout(&mine, "").await, 204);

        ends(closed_within(&mut a, A_POLL).await, ENDED);
        assert_eq!(
            closed_within(&mut b, NOT_YET).await,
            None,
            "{sock:?}: the other session stays"
        );
        // The session is over for new sockets too.
        let cookie = format!("__Host-mf_sid={mine}");
        let refused = open(w.addr, sock, &[("cookie", &cookie), ("origin", APP)]).await;
        assert!(refused.err().is_some_and(|e| e.contains("401")), "{sock:?}");
    }
}

#[tokio::test]
async fn signing_out_everywhere_closes_every_socket_of_the_person() {
    let w = world().await;
    let (one, two) = (w.sign_in().await, w.sign_in().await);
    let mut sockets = Vec::new();
    for sock in BOTH {
        sockets.push(w.socket(&one, sock).await);
        sockets.push(w.socket(&two, sock).await);
    }

    assert_eq!(w.logout(&one, r#"{"all": true}"#).await, 204);

    for ws in &mut sockets {
        ends(closed_within(ws, A_POLL).await, ENDED);
    }
}

#[tokio::test]
async fn a_back_channel_logout_closes_the_sockets_of_the_sign_in_it_names() {
    let w = world().await;
    for sock in BOTH {
        let (a, b) = (w.sign_in().await, w.sign_in().await);
        let sid_a = w.sid_of(&a);
        let mut named = w.socket(&a, sock).await;
        let mut other = w.socket(&b, sock).await;

        // A token with the sid of the first sign-in: only its sockets close.
        let delivery = w
            .idp
            .control()
            .deliver_logout(WEB, Some(SUB), Some(&sid_a))
            .await;
        assert_eq!(delivery.unwrap().status, Some(200));
        ends(closed_within(&mut named, A_POLL).await, ENDED);
        assert_eq!(closed_within(&mut other, NOT_YET).await, None, "{sock:?}");

        // A token for the subject alone: every session of the person.
        let delivery = w.idp.control().deliver_logout(WEB, Some(SUB), None).await;
        assert_eq!(delivery.unwrap().status, Some(200));
        ends(closed_within(&mut other, A_POLL).await, ENDED);
    }
}

#[tokio::test]
async fn the_provider_ending_the_sign_in_closes_the_sockets_over_both_kinds_of_socket() {
    let w = world().await;
    let cookie = w.sign_in().await;
    let mut ws = Vec::new();
    for sock in BOTH {
        ws.push(w.socket(&cookie, sock).await);
    }
    let url = format!("{}/end-session?client_id={WEB}", w.idp.issuer());
    let reply = request("GET", &url, &[], b"", Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    for socket in &mut ws {
        ends(closed_within(socket, A_POLL).await, ENDED);
    }
}

#[tokio::test]
async fn a_replayed_or_refused_token_closes_nothing() {
    let w = world().await;
    w.idp.control().set(Fault::ReplayedJti, true);
    let first = w.sign_in().await;
    let mut gone = w.socket(&first, Sock::Submit).await;
    let delivery = w.idp.control().deliver_logout(WEB, Some(SUB), None).await;
    assert_eq!(delivery.unwrap().status, Some(200));
    ends(closed_within(&mut gone, A_POLL).await, ENDED);

    // The person signs in again and has a socket; the provider's retry is a replay, which ends nothing more.
    let second = w.sign_in().await;
    let mut kept = w.socket(&second, Sock::Live).await;
    let replay = w.idp.control().deliver_logout(WEB, Some(SUB), None).await;
    assert_eq!(replay.unwrap().status, Some(200));
    assert_eq!(
        closed_within(&mut kept, SOON).await,
        None,
        "a replay is not a sign-out"
    );

    // A token that breaks a rule is refused and ends nothing either.
    w.idp.control().set(Fault::ReplayedJti, false);
    w.idp.control().set(Fault::BadSignature, true);
    let bad = w.idp.control().deliver_logout(WEB, Some(SUB), None).await;
    assert_eq!(bad.unwrap().status, Some(400));
    assert_eq!(closed_within(&mut kept, SOON).await, None);
}

#[tokio::test]
async fn a_sign_out_from_another_site_ends_nothing() {
    let w = world().await;
    let cookie = w.sign_in().await;
    let mut ws = w.socket(&cookie, Sock::Live).await;
    let response = w
        .http
        .post(format!("http://{}/v1/session/logout", w.addr))
        .header("cookie", format!("__Host-mf_sid={cookie}"))
        .header("origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    assert_eq!(closed_within(&mut ws, SOON).await, None);
}
