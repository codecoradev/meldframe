//! What the fake is told (`Settings`: the clients it knows, the person it signs in, the clock) and what it keeps (the
//! switches, the key phase, the codes, the refresh tokens and the sign-ins), behind one lock that is never held across
//! an await.

use crate::keys::Key;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A registered client. The redirect addresses are compared as strings, as Gatehouse documents.
#[derive(Debug, Clone)]
pub struct Client {
    pub id: String,
    /// `None` is a public client (no secret, the `none` method of the token endpoint).
    pub secret: Option<String>,
    pub redirect_uris: Vec<String>,
    /// Where the fake delivers a back-channel logout token for this client; `None`: it delivers none.
    pub backchannel_logout_uri: Option<String>,
    /// The addresses an end-session request of this client may send the browser to, compared as strings.
    pub post_logout_redirect_uris: Vec<String>,
    /// Whether the client may call the grant revoke endpoint (a server-to-server call with its secret).
    pub may_revoke_grants: bool,
}

impl Client {
    pub fn confidential(id: &str, secret: &str) -> Client {
        Client {
            secret: Some(secret.to_owned()),
            ..Client::public(id)
        }
    }
    pub fn public(id: &str) -> Client {
        Client {
            id: id.to_owned(),
            secret: None,
            redirect_uris: Vec::new(),
            backchannel_logout_uri: None,
            post_logout_redirect_uris: Vec::new(),
            may_revoke_grants: false,
        }
    }
    pub fn redirect(mut self, uri: &str) -> Client {
        self.redirect_uris.push(uri.to_owned());
        self
    }
    pub fn backchannel_logout(mut self, uri: &str) -> Client {
        self.backchannel_logout_uri = Some(uri.to_owned());
        self
    }
    pub fn post_logout_redirect(mut self, uri: &str) -> Client {
        self.post_logout_redirect_uris.push(uri.to_owned());
        self
    }
    pub fn may_revoke_grants(mut self) -> Client {
        self.may_revoke_grants = true;
        self
    }
}

/// The person the fake signs in at `/authorize`: no password, no screen, a subject and a name.
#[derive(Debug, Clone)]
pub struct Person {
    pub sub: String,
    pub name: String,
}

/// The time the fake writes into tokens: the system's, or a fixed second a test moves (`set`).
#[derive(Debug, Clone, Default)]
pub struct Clock(Arc<AtomicU64>);

impl Clock {
    pub fn system() -> Clock {
        Clock::default()
    }
    pub fn fixed(secs: u64) -> Clock {
        Clock(Arc::new(AtomicU64::new(secs.max(1))))
    }
    pub fn set(&self, secs: u64) {
        self.0.store(secs.max(1), Ordering::SeqCst);
    }
    pub fn now(&self) -> u64 {
        match self.0.load(Ordering::SeqCst) {
            0 => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            fixed => fixed,
        }
    }
}

/// What a `FakeIdp` starts with.
#[derive(Debug, Clone)]
pub struct Settings {
    pub clients: Vec<Client>,
    /// `None`: the person cancels (`access_denied`).
    pub person: Option<Person>,
    pub clock: Clock,
    /// Whether `meldframe:read`, `meldframe:change` and `meldframe:delete` are scopes the provider serves (today
    /// Gatehouse does not: a request for one is `invalid_scope`).
    pub serve_tier_words: bool,
    /// The life of an access token and of an ID token, in seconds.
    pub token_ttl: u64,
}

impl Settings {
    pub fn new(clients: Vec<Client>) -> Settings {
        Settings {
            clients,
            person: Some(Person {
                sub: "gh_person_1".to_owned(),
                name: "Test Person".to_owned(),
            }),
            clock: Clock::system(),
            serve_tier_words: false,
            token_ttl: 3600,
        }
    }

    /// Refuses what the fake would otherwise serve wrongly: no client, an empty or repeated id.
    pub(crate) fn check(&self) -> Result<(), String> {
        let mut seen = Vec::new();
        for c in &self.clients {
            if c.id.is_empty() || seen.contains(&&c.id) {
                return Err("a client id is empty or used twice".to_owned());
            }
            seen.push(&c.id);
        }
        if self.clients.is_empty() {
            return Err("no client is registered".to_owned());
        }
        Ok(())
    }
}

/// A failure the fake can be told to commit. Each is a state a consumer must refuse or survive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Every connection is dropped as it is accepted: the provider is not there. A connection that is open already is
    /// reset at its next read or write.
    Down,
    /// Every endpoint answers `500` with an empty body.
    Empty500,
    /// Every token, and the `iss` of an authorization response, names another issuer.
    WrongIssuer,
    /// Every token is for another audience.
    WrongAudience,
    /// Every token expired an hour ago.
    Expired,
    /// Every token's signature has a byte changed.
    BadSignature,
    /// Every token's header names the `typ` of another kind of token.
    WrongType,
    /// Every logout token has the same `jti`, so the second one delivered is a replay (the other tokens have no replay
    /// rule to break: an access token is a bearer credential and an ID token is read once).
    ReplayedJti,
    /// The revoke endpoint refuses the call (`403`) and revokes nothing.
    RevokeRefused,
    /// The revoke endpoint answers `{"revoked": false}` and revokes nothing.
    RevokeFalse,
}

#[derive(Debug)]
pub(crate) struct Code {
    pub client_id: String,
    pub redirect_uri: String,
    pub challenge: String,
    pub scope: Vec<String>,
    pub nonce: Option<String>,
    pub resource: Option<String>,
    pub sub: String,
    pub sid: String,
    pub made_at: u64,
}

#[derive(Debug)]
pub(crate) struct Refresh {
    pub client_id: String,
    pub sub: String,
    pub sid: String,
    pub scope: Vec<String>,
    pub resource: Option<String>,
}

/// A sign-in: a code the fake redeemed for a client, which an end-session ends.
#[derive(Debug, Clone)]
pub(crate) struct SignIn {
    pub sid: String,
    pub sub: String,
    pub client_id: String,
}

/// A back-channel logout delivery the fake made (or tried to make).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub client_id: String,
    pub sid: Option<String>,
    /// The status the address answered; `None`: it was not reached (nobody listened, the time ran out, or the address
    /// is not `http` on loopback, which the fake never calls).
    pub status: Option<u16>,
}

#[derive(Debug)]
pub(crate) struct Inner {
    pub faults: Vec<Fault>,
    pub delay: Duration,
    pub skew: i64,
    pub published: Vec<Key>,
    pub signer: Key,
    pub person: Option<Person>,
    pub counter: u64,
    pub codes: HashMap<String, Code>,
    pub refresh: HashMap<String, Refresh>,
    pub signins: Vec<SignIn>,
    pub deliveries: Vec<Delivery>,
}

impl Inner {
    pub fn has(&self, fault: Fault) -> bool {
        self.faults.contains(&fault)
    }
    /// A fresh unguessable text with a readable prefix.
    pub fn random(&mut self, prefix: &str) -> String {
        use base64::Engine as _;
        let mut bytes = [0u8; 18];
        getrandom::fill(&mut bytes).expect("the system has randomness");
        self.counter += 1;
        let text = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
        format!("{prefix}{}-{text}", self.counter)
    }
}

#[derive(Debug)]
pub(crate) struct Shared {
    pub issuer: String,
    pub settings: Settings,
    inner: Mutex<Inner>,
}

impl Shared {
    pub fn new(issuer: String, settings: Settings) -> Shared {
        let person = settings.person.clone();
        Shared {
            issuer,
            settings,
            inner: Mutex::new(Inner {
                faults: Vec::new(),
                delay: Duration::ZERO,
                skew: 0,
                published: vec![Key::A],
                signer: Key::A,
                person,
                counter: 0,
                codes: HashMap::new(),
                refresh: HashMap::new(),
                signins: Vec::new(),
                deliveries: Vec::new(),
            }),
        }
    }
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn now(&self) -> u64 {
        self.settings.clock.now()
    }
    pub fn client(&self, id: &str) -> Option<&Client> {
        self.settings.clients.iter().find(|c| c.id == id)
    }
    /// The scope words the provider serves.
    pub fn serves(&self, word: &str) -> bool {
        use meldframe_oidc::{SCOPE_CHANGE, SCOPE_DELETE, SCOPE_READ};
        matches!(word, "openid" | "profile" | "email" | "offline_access")
            || (self.settings.serve_tier_words
                && [SCOPE_READ, SCOPE_CHANGE, SCOPE_DELETE].contains(&word))
    }
}
