//! The fake provider with a web client, the client under test, a clock that both move, and the steps of a login.
#![allow(dead_code)]

pub mod admin;
pub mod agent;
pub mod signin;
pub mod signout;
pub mod stub;
pub mod tls;

use meldframe_fake_idp::{Client, Clock as FakeClock, FakeIdp, Settings as FakeSettings, request};
use meldframe_http_oidc::{Clock, OidcClient, OidcError, Settings};
use meldframe_oidc::{Attempt, Redeemed, Returned};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const NOW: u64 = 1_800_000_000;
pub const WEB: &str = "mf_web_client";
pub const SECRET: &str = "a-secret-of-the-test-web-client";
pub const REDIRECT: &str = "https://meldframe.example/v1/auth/callback";
pub const AGENT: &str = "agent_client";
pub const AGENT_REDIRECT: &str = "http://127.0.0.1:33418/callback";
pub const RESOURCE: &str = "http://127.0.0.1:8080/mcp";
pub const HOUR: u64 = 3600;
pub const MINUTE: u64 = 60;

/// One wall clock for the client and for the fake: moving it moves both, so a token the fake writes is judged at the
/// time the client believes it is.
#[derive(Clone)]
pub struct Time {
    mine: Arc<Mine>,
    theirs: FakeClock,
}

#[derive(Debug)]
struct Mine(AtomicU64);

impl Clock for Mine {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl fmt::Debug for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Time({})", self.now())
    }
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
    pub fn set(&self, secs: u64) {
        self.mine.0.store(secs, Ordering::SeqCst);
        self.theirs.set(secs);
    }
    pub fn advance(&self, secs: u64) {
        self.set(self.now() + secs);
    }
    /// Moves only the client's clock (the fake's stays): a client that is wrong about the time.
    pub fn set_client_only(&self, secs: u64) {
        self.mine.0.store(secs, Ordering::SeqCst);
    }
    pub fn clock(&self) -> Arc<dyn Clock> {
        self.mine.clone()
    }
    pub fn fake(&self) -> FakeClock {
        self.theirs.clone()
    }
}

/// The fake with the web client (confidential, may revoke), an agent client and the shared clock.
pub async fn start(time: &Time) -> FakeIdp {
    let settings = fake_settings(time, |s| s);
    FakeIdp::start(settings)
        .await
        .expect("the fake starts on loopback")
}

pub fn fake_settings(
    time: &Time,
    tweak: impl FnOnce(FakeSettings) -> FakeSettings,
) -> FakeSettings {
    let web = Client::confidential(WEB, SECRET)
        .redirect(REDIRECT)
        .may_revoke_grants();
    let mut settings = FakeSettings::new(vec![web, Client::public(AGENT).redirect(AGENT_REDIRECT)]);
    settings.clock = time.fake();
    tweak(settings)
}

/// Settings for the web client of the fake, with a short time limit so that a test of a timeout is quick.
pub fn settings_for(issuer: &str) -> Settings {
    Settings::new(issuer, WEB, SECRET, REDIRECT)
        .expect("good settings")
        .timeout(Duration::from_millis(1500))
        .expect("a good limit")
}

pub fn client(issuer: &str, time: &Time) -> OidcClient {
    OidcClient::new(settings_for(issuer), time.clock()).expect("a client")
}

pub fn client_with(settings: Settings, time: &Time) -> OidcClient {
    OidcClient::new(settings, time.clock()).expect("a client")
}

/// The error of a refused code: the provider's word for it.
pub fn refused(refusal: meldframe_http_oidc::Refusal) -> OidcError {
    OidcError::Exchange(meldframe_http_oidc::ExchangeProblem::Refused(refusal))
}

/// A stub provider whose token endpoint answers what `answer` makes, and a client of it that has a short time limit.
pub async fn scripted(
    answer: impl Fn() -> stub::Answer + Send + Sync + 'static,
) -> (Served, OidcClient, Redeemed, Time) {
    let served = Served::start(&[meldframe_fake_idp::Key::A]).await;
    served.answer_token(answer);
    let time = Time::at(NOW);
    let settings = settings_for(served.issuer())
        .timeout(Duration::from_millis(400))
        .unwrap();
    let client = client_with(settings, &time);
    let redeemed = offline_redeemed(served.issuer(), NOW);
    (served, client, redeemed, time)
}

/// The error of one sign-in against a token endpoint that answers what `answer` makes, with the check that the code
/// was sent once and no more.
pub async fn answered(answer: impl Fn() -> stub::Answer + Send + Sync + 'static) -> OidcError {
    let (served, client, redeemed, _) = scripted(answer).await;
    let error = err(client.sign_in("a-code", &redeemed).await);
    assert_eq!(
        served.token_requests(),
        1,
        "one request, and never a second for the same code"
    );
    error
}

/// A new attempt. Each has entropy of its own, as it has in the server (the rules refuse a weak one).
pub fn attempt(when: u64) -> Attempt {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let n = COUNT.fetch_add(1, Ordering::SeqCst) as usize;
    Attempt::begin(&std::array::from_fn(|i| (i * 7 + 3 + n * 11) as u8), when)
        .expect("entropy the rules accept")
}

/// A login that came back from the provider: the code, and what the callback proved.
pub struct Back {
    pub code: String,
    pub redeemed: Redeemed,
    pub params: HashMap<String, String>,
}

/// The browser goes to the fake with the client's authorization URL and comes back with a code. `when` is the time of
/// the attempt.
pub async fn back_from_login(client: &OidcClient, issuer: &str, when: u64) -> Back {
    let attempt = attempt(when);
    let url = client.authorization_url(&attempt).await.expect("a URL");
    let reply = request("GET", &url, &[], b"", Duration::from_secs(5))
        .await
        .expect("a reply");
    assert_eq!(reply.status, 302, "{}", reply.text());
    let location = reply.header("location").expect("a Location");
    let query = location.split_once('?').expect("a query").1;
    let params: HashMap<String, String> =
        serde_urlencoded::from_str::<Vec<(String, String)>>(query)
            .unwrap()
            .into_iter()
            .collect();
    let redeemed = attempt
        .finish(
            Returned {
                state: &params["state"],
                iss: params.get("iss").map(String::as_str),
            },
            issuer,
            when,
        )
        .expect("the response is for this attempt");
    Back {
        code: params["code"].clone(),
        redeemed,
        params,
    }
}

/// The code of a login of the web client, redeemed at once.
pub async fn login(
    client: &OidcClient,
    idp: &FakeIdp,
    time: &Time,
) -> Result<meldframe_http_oidc::SignedIn, OidcError> {
    let back = back_from_login(client, idp.issuer(), time.now()).await;
    client.sign_in(&back.code, &back.redeemed).await
}

/// `Err` as the error, with a message that says what it was when it was not.
pub fn err<T: fmt::Debug>(result: Result<T, OidcError>) -> OidcError {
    match result {
        Ok(value) => panic!("expected a refusal, got {value:?}"),
        Err(error) => error,
    }
}

/// A discovery document for a provider at `issuer`, with the endpoints at `issuer` too.
pub fn discovery_doc(issuer: &str) -> serde_json::Value {
    serde_json::json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/jwks.json"),
        "end_session_endpoint": format!("{issuer}/end-session"),
        "response_types_supported": ["code"],
        "code_challenge_methods_supported": ["S256"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post"],
        "authorization_response_iss_parameter_supported": true,
    })
}

/// The key set of the fake, as text, for a stub to serve.
pub async fn fake_key_set(idp: &FakeIdp) -> Vec<u8> {
    let reply = request(
        "GET",
        &idp.url("/jwks.json"),
        &[],
        b"",
        Duration::from_secs(5),
    )
    .await
    .expect("a reply");
    assert_eq!(reply.status, 200);
    reply.body
}

/// A stub that serves one discovery document at the standard path (the good one for its own address, changed by
/// `tweak`) and answers `404` to everything else.
pub async fn discovery_stub(
    tweak: impl Fn(&mut serde_json::Value, &str) + Send + Sync + 'static,
) -> stub::Stub {
    stub::Stub::start_with(|issuer| {
        let issuer = issuer.to_owned();
        Box::new(move |req| {
            if req.path != "/.well-known/openid-configuration" {
                return stub::reply(404, &[], b"");
            }
            let mut doc = discovery_doc(&issuer);
            tweak(&mut doc, &issuer);
            stub::json(200, &doc.to_string())
        })
    })
    .await
}

type Maker = Arc<dyn Fn() -> stub::Answer + Send + Sync>;

/// A provider made of a stub: the good discovery document, and a key set (and a token endpoint) whose answer a test
/// changes while the client holds what it fetched.
pub struct Served {
    pub stub: stub::Stub,
    keys: Arc<std::sync::Mutex<Maker>>,
    token: Arc<std::sync::Mutex<Maker>>,
}

impl Served {
    pub async fn start(keys: &[meldframe_fake_idp::Key]) -> Served {
        Served::start_tweaked(keys, |_| {}).await
    }

    /// As `start`, with the discovery document changed by `tweak`.
    pub async fn start_tweaked(
        keys: &[meldframe_fake_idp::Key],
        tweak: impl Fn(&mut serde_json::Value) + Send + Sync + 'static,
    ) -> Served {
        let keys_now: Arc<std::sync::Mutex<Maker>> =
            Arc::new(std::sync::Mutex::new(Arc::new(|| stub::Answer::Close)));
        let token_now: Arc<std::sync::Mutex<Maker>> =
            Arc::new(std::sync::Mutex::new(Arc::new(|| stub::Answer::Close)));
        let (k, t) = (keys_now.clone(), token_now.clone());
        let stub = stub::Stub::start_with(move |base| {
            let base = base.to_owned();
            Box::new(move |req| match req.path.as_str() {
                "/.well-known/openid-configuration" => {
                    let mut doc = discovery_doc(&base);
                    tweak(&mut doc);
                    stub::json(200, &doc.to_string())
                }
                "/jwks.json" => (k.lock().unwrap().clone())(),
                "/token" => (t.lock().unwrap().clone())(),
                _ => stub::reply(404, &[], b""),
            })
        })
        .await;
        let served = Served {
            stub,
            keys: keys_now,
            token: token_now,
        };
        served.publish(keys);
        served
    }

    /// The key set of these keys, as the fake publishes them.
    pub fn set_of(keys: &[meldframe_fake_idp::Key]) -> Vec<u8> {
        serde_json::json!({ "keys": keys.iter().map(|k| k.jwk()).collect::<Vec<_>>() })
            .to_string()
            .into_bytes()
    }

    pub fn publish(&self, keys: &[meldframe_fake_idp::Key]) {
        self.serve_keys(Served::set_of(keys));
    }

    /// Serves this body as the key set, with the right content type.
    pub fn serve_keys(&self, body: Vec<u8>) {
        self.answer_keys(move || stub::reply(200, &[("Content-Type", "application/json")], &body));
    }

    pub fn answer_keys(&self, make: impl Fn() -> stub::Answer + Send + Sync + 'static) {
        *self.keys.lock().unwrap() = Arc::new(make);
    }

    pub fn answer_token(&self, make: impl Fn() -> stub::Answer + Send + Sync + 'static) {
        *self.token.lock().unwrap() = Arc::new(make);
    }

    pub fn issuer(&self) -> &str {
        &self.stub.issuer
    }

    pub fn key_requests(&self) -> usize {
        self.stub.count_of("/jwks.json")
    }

    pub fn token_requests(&self) -> usize {
        self.stub.count_of("/token")
    }
}

/// A login that was never sent anywhere: what the callback proves for an attempt begun at `when`, for a test whose
/// provider is a stub.
pub fn offline_redeemed(issuer: &str, when: u64) -> Redeemed {
    let attempt = Attempt::begin(&std::array::from_fn(|i| (i * 5 + 1) as u8), when).unwrap();
    let state = attempt.state().to_owned();
    attempt
        .finish(
            Returned {
                state: &state,
                iss: None,
            },
            issuer,
            when,
        )
        .expect("the response is for this attempt")
}

/// A token-shaped string whose header names `kid`: no claim, no signature. It is only ever used to ask for a key set.
pub fn token_naming(kid: &str) -> String {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let header = serde_json::json!({"alg": "RS256", "typ": "JWT", "kid": kid}).to_string();
    format!(
        "{}.{}.{}",
        b64.encode(header),
        b64.encode("{}"),
        b64.encode("sig")
    )
}

/// The error of a discovery fetch against a stub whose document `tweak` changes.
pub async fn discovery_error(
    tweak: impl Fn(&mut serde_json::Value, &str) + Send + Sync + 'static,
) -> OidcError {
    let stub = discovery_stub(tweak).await;
    let time = Time::at(NOW);
    let client = client(&stub.issuer, &time);
    err(client.discovery().await)
}

/// The two key names of the fake.
pub const A: &str = "fake-key-a";
pub const B: &str = "fake-key-b";

/// A served provider that holds `keys`, a client of it and the clock they share.
pub async fn with(keys: &[meldframe_fake_idp::Key]) -> (Served, OidcClient, Time) {
    let served = Served::start(keys).await;
    let time = Time::at(NOW);
    let client = client(served.issuer(), &time);
    (served, client, time)
}

pub fn found(set: &meldframe_oidc::Jwks, kid: &str) -> bool {
    matches!(set.get(kid), meldframe_oidc::Lookup::Found(_))
}

pub fn outage(cause: meldframe_http_oidc::Cause) -> OidcError {
    OidcError::Unavailable(cause)
}
