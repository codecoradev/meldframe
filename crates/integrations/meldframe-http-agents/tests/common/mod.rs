//! The fake provider, the OIDC client of it, a grant table in memory, the resolver under test and one clock that all of
//! them read, so a test moves an hour in one call.
#![allow(dead_code)]

use meldframe_auth::Authenticator;
use meldframe_auth::{AuthError, Credential, Identity, PublicOrigin, WallClock};
use meldframe_fake_idp::{Client, Clock as FakeClock, FakeIdp, Settings as FakeSettings};
use meldframe_http_agents::{BearerResolver, Entropy, Observer, Protected, TierMode};
use meldframe_http_oidc::{Clock, OidcClient, Settings};
use meldframe_identity::{
    Grant, GrantId, IdentityStore, MemoryIdentity, NewIds, SignIn, SignedIn, SignupPolicy, Subject,
    TierCap,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const NOW: u64 = 1_800_000_000;
pub const ORIGIN: &str = "http://127.0.0.1:8080";
pub const RESOURCE: &str = "http://127.0.0.1:8080/mcp";
pub const AGENT: &str = "agent_client";
pub const OTHER_AGENT: &str = "other_agent_client";
pub const SUB: &str = "user-ada";
pub const HOUR: u64 = 3600;
pub const MINUTE: u64 = 60;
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

/// One wall clock for the client, the fake and the resolver.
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
    pub fn set(&self, secs: u64) {
        self.mine.0.store(secs, Ordering::SeqCst);
        self.theirs.set(secs);
    }
    pub fn advance(&self, secs: u64) {
        self.set(self.now() + secs);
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

pub struct World {
    pub time: Time,
    pub idp: FakeIdp,
    pub protected: Protected,
    pub store: Arc<Mutex<MemoryIdentity>>,
    pub resolver: BearerResolver<MemoryIdentity>,
    pub seen: Arc<Mutex<Vec<&'static str>>>,
    pub person: SignedIn,
    pub subject: Subject,
}

pub async fn world() -> World {
    world_in(TierMode::Off).await
}

pub async fn world_in(mode: TierMode) -> World {
    build(mode, 3600, None).await
}

/// A world whose resolver binds the sockets of an agent's tokens to their grants in `live` (slice 16a).
pub async fn world_bound(live: Arc<meldframe_auth::LiveGrants>) -> World {
    build(TierMode::Off, 3600, Some(live)).await
}

/// A world whose provider writes tokens that live `ttl` seconds.
pub async fn world_ttl(ttl: u64) -> World {
    build(TierMode::Off, ttl, None).await
}

async fn build(mode: TierMode, ttl: u64, live: Option<Arc<meldframe_auth::LiveGrants>>) -> World {
    let time = Time::at(NOW);
    let mut settings = FakeSettings::new(vec![
        Client::confidential("web", "a-secret-of-the-test-web-client")
            .redirect("https://meldframe.example/v1/auth/callback"),
        Client::public(AGENT).redirect("http://127.0.0.1:33418/callback"),
    ]);
    settings.clock = time.fake_clock();
    settings.token_ttl = ttl;
    let idp = FakeIdp::start(settings).await.expect("the fake starts");
    let oidc_settings = Settings::new(
        idp.issuer(),
        "web",
        "a-secret-of-the-test-web-client",
        "https://meldframe.example/v1/auth/callback",
    )
    .expect("settings")
    .timeout(Duration::from_millis(1500))
    .expect("a limit");
    let oidc = OidcClient::new(oidc_settings, time.clock()).expect("a client");
    let issuer = oidc.settings().issuer().to_owned();
    let protected = Protected::new(&PublicOrigin::parse(ORIGIN).unwrap(), &issuer, mode).unwrap();

    let mut memory = MemoryIdentity::new();
    let subject = Subject::new(&issuer, SUB).expect("a subject");
    let person = memory
        .sign_in(SignIn::new(
            subject.clone(),
            "Ada",
            NewIds::from_entropy(&[7; 26]),
            SignupPolicy::Open { max_people: 100 },
        ))
        .expect("a person");
    let store = Arc::new(Mutex::new(memory));

    let counter = Arc::new(AtomicU64::new(1));
    let entropy: Entropy = Arc::new(move || {
        let n = counter.fetch_add(1, Ordering::SeqCst);
        let mut bytes = [0u8; meldframe_identity::ID_ENTROPY];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (n as u8).wrapping_mul(31).wrapping_add(i as u8);
        }
        bytes
    });
    let seen: Arc<Mutex<Vec<&'static str>>> = Arc::default();
    let log = seen.clone();
    let observer: Observer = Arc::new(move |code| log.lock().unwrap().push(code));
    let mut resolver = BearerResolver::new(oidc, &protected, store.clone(), time.wall(), entropy)
        .observed(observer);
    if let Some(live) = live {
        resolver = resolver.bound(live);
    }
    World {
        time,
        idp,
        protected,
        store,
        resolver,
        seen,
        person,
        subject,
    }
}

impl Time {
    pub fn fake_clock(&self) -> FakeClock {
        self.theirs.clone()
    }
}

impl World {
    /// An access token of the agent client for the right resource, with every tier word.
    pub fn token(&self) -> String {
        self.token_of(AGENT, SUB, ALL, RESOURCE)
    }

    pub fn token_of(&self, client: &str, sub: &str, scope: &[&str], resource: &str) -> String {
        self.idp
            .control()
            .access_token(client, sub, scope, resource)
    }

    pub async fn call(&self, token: &str) -> Result<Identity, AuthError> {
        self.resolver.authenticate(Credential::bearer(token)).await
    }

    /// The codes told to the observer since the last call to this.
    pub fn codes(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }

    /// A call that must be refused, with the code the observer was told.
    pub async fn refused(&self, token: &str) -> (AuthError, Vec<&'static str>) {
        self.codes();
        let error = match self.call(token).await {
            Ok(who) => panic!("expected a refusal, got {:?}", who.principal()),
            Err(e) => e,
        };
        (error, self.codes())
    }

    /// The grant of the person for `client`, newest.
    pub fn grant(&self, client: &str) -> Option<Grant> {
        let store = self.store.lock().unwrap();
        store
            .grants_of(&self.person.person.id)
            .unwrap()
            .into_iter()
            .rev()
            .find(|g| g.client.as_str() == client)
    }

    pub fn grants(&self) -> Vec<Grant> {
        self.store
            .lock()
            .unwrap()
            .grants_of(&self.person.person.id)
            .unwrap()
    }

    pub fn approve(&self, id: &GrantId, cap: TierCap) -> Grant {
        self.store
            .lock()
            .unwrap()
            .approve_grant(&self.person.person.id, id, cap, self.time.ms())
            .expect("approved")
    }

    pub fn revoke(&self, id: &GrantId) {
        self.store
            .lock()
            .unwrap()
            .revoke_grant(&self.person.person.id, id, self.time.ms())
            .expect("revoked");
    }

    /// A pending grant for the agent client, approved with `cap`: the first token has been spent on making it.
    pub async fn active(&self, cap: TierCap) -> Grant {
        let (error, _) = self.refused(&self.token()).await;
        assert!(matches!(error, AuthError::Denied(_)));
        let id = self.grant(AGENT).expect("a pending grant").id;
        self.approve(&id, cap)
    }

    /// The provider answers that it revoked the client's tokens.
    pub fn confirm(&self, id: &GrantId) {
        self.store
            .lock()
            .unwrap()
            .record_revoke(
                id,
                meldframe_identity::RevokeAnswer::Confirmed,
                self.time.ms(),
            )
            .expect("recorded");
    }

    /// The person allows a revoked client again with `cap`.
    pub fn allow_again(&self, id: &GrantId, cap: TierCap) -> Grant {
        let ticket = meldframe_identity::GrantTicket {
            id: GrantId::from_entropy(&[99; meldframe_identity::ID_ENTROPY]),
            name: None,
        };
        self.store
            .lock()
            .unwrap()
            .allow_again(&self.person.person.id, id, cap, &ticket, self.time.ms())
            .expect("allowed again")
    }
}
