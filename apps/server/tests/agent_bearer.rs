//! ADR-0022, slice 15c: the bearer resolver behind the real MCP route. The whole server as `main.rs` wires it, on a real
//! socket, with the fake identity provider issuing resource-bound access tokens, the grant table in memory and a real
//! MCP client (rmcp) for the calls that succeed. Raw requests keep every header of the answers that do not.

mod agent_world;
mod mcp_common;
mod principal_world;

use agent_world::*;
use mcp_common::{Harness, call, connect};
use meldframe_fake_idp::{Client, FakeIdp, Fault, Settings as FakeSettings};
use meldframe_http::{AuthFuture, Authenticator, Credential, Identity, PublicOrigin};
use meldframe_http_agents::{BearerResolver, Entropy, Protected, TierMode};
use meldframe_http_oidc::{OidcClient, Settings, SystemClock};
use meldframe_identity::{
    GrantId, IdentityStore, MemoryIdentity, NewIds, SignIn, SignedIn, SignupPolicy, Subject,
    TierCap,
};
use meldframe_principal::Principal;
use principal_world::{Wiring, world_with};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CLIENT: &str = "agent_client";
const SUB: &str = "user-ada";
const RESOURCE: &str = "http://127.0.0.1:8080/mcp";
const PERSON_TOKEN: &str = "person-token-ada-0001";

/// What the server's authenticator is in these tests: a person's development token, which only a person has, and the
/// bearer resolver for every other token.
struct Seam {
    resolver: BearerResolver<MemoryIdentity>,
}

impl Authenticator for Seam {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        if credential.as_bearer() == Some(PERSON_TOKEN) {
            let who = Identity::new(Principal::person("ws_1", "user:ada"));
            return Box::pin(std::future::ready(Ok(who)));
        }
        self.resolver.authenticate(credential)
    }
}

struct Up {
    h: Harness,
    idp: FakeIdp,
    store: Arc<Mutex<MemoryIdentity>>,
    person: SignedIn,
}

async fn up(mode: TierMode) -> Up {
    let mut settings = FakeSettings::new(vec![
        Client::confidential("web", "a-secret-of-the-test-web-client")
            .redirect("https://meldframe.example/v1/auth/callback"),
        Client::public(CLIENT).redirect("http://127.0.0.1:33418/callback"),
    ]);
    settings.token_ttl = 3600;
    let idp = FakeIdp::start(settings).await.expect("the fake starts");
    let oidc = OidcClient::new(
        Settings::new(
            idp.issuer(),
            "web",
            "a-secret-of-the-test-web-client",
            "https://meldframe.example/v1/auth/callback",
        )
        .unwrap()
        .timeout(Duration::from_millis(1500))
        .unwrap(),
        Arc::new(SystemClock),
    )
    .unwrap();
    let issuer = oidc.settings().issuer().to_owned();
    let protected = Protected::new(
        &PublicOrigin::parse("http://127.0.0.1:8080").unwrap(),
        &issuer,
        mode,
    )
    .expect("the protected resource");

    let mut memory = MemoryIdentity::new();
    let person = memory
        .sign_in(SignIn::new(
            Subject::new(&issuer, SUB).unwrap(),
            "Ada",
            NewIds::from_entropy(&[7; 26]),
            SignupPolicy::Open { max_people: 10 },
        ))
        .unwrap();
    let store = Arc::new(Mutex::new(memory));
    let counter = Arc::new(AtomicU64::new(1));
    let entropy: Entropy = Arc::new(move || {
        let n = counter.fetch_add(1, Ordering::SeqCst) as u8;
        std::array::from_fn(|i| n.wrapping_mul(29).wrapping_add(i as u8))
    });
    let resolver = BearerResolver::new(oidc, &protected, store.clone(), Arc::new(now_ms), entropy);
    let h = world_with(Wiring {
        protected: Some(protected),
        auth: Some(Arc::new(Seam { resolver })),
        agents_only: true,
        ..Wiring::default()
    })
    .await;
    Up {
        h,
        idp,
        store,
        person,
    }
}

impl Up {
    fn token(&self) -> String {
        self.idp.control().access_token(
            CLIENT,
            SUB,
            &["offline_access", "meldframe:read"],
            RESOURCE,
        )
    }

    /// The first request of an MCP exchange with `token`, as raw as the socket gives it.
    async fn initialize(&self, token: &str) -> Raw {
        let bearer = format!("Bearer {token}");
        send(
            &self.h,
            "POST",
            "/mcp",
            &mcp_post(&[("authorization", &bearer)]),
            Some(INITIALIZE),
        )
        .await
    }

    fn grant(&self) -> meldframe_identity::Grant {
        self.store
            .lock()
            .unwrap()
            .grants_of(&self.person.person.id)
            .unwrap()
            .pop()
            .expect("a grant")
    }

    fn approve(&self, id: &GrantId, cap: TierCap) {
        self.store
            .lock()
            .unwrap()
            .approve_grant(&self.person.person.id, id, cap, now_ms())
            .unwrap();
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[tokio::test]
async fn the_first_call_is_grant_pending_and_an_approved_grant_is_let_in_as_its_agent() {
    let u = up(TierMode::Off).await;
    let token = u.token();

    // The first token of a client makes a pending grant, and the answer says so: a 403 with no challenge, so the client
    // does not send the person round authorization again.
    let r = u.initialize(&token).await;
    assert_eq!(r.status, 403, "{r:?}");
    assert_eq!(r.json()["error"]["code"], "grant_pending");
    assert_eq!(r.json()["error"]["retryable"], false);
    assert!(r.all("www-authenticate").is_empty(), "{r:?}");
    assert!(!r.body.contains(&token) && !r.body.contains(SUB), "{r:?}");
    let Err(err) = try_connect(&u.h, Some(&token)).await else {
        panic!("a real client is refused");
    };
    assert!(!err.contains(&token), "{err}");
    assert_eq!(
        u.store
            .lock()
            .unwrap()
            .grants_of(&u.person.person.id)
            .unwrap()
            .len(),
        1,
        "two refused calls, one grant"
    );

    // The person approves with Read only: the same token gets in, as the agent of the grant.
    let grant = u.grant();
    u.approve(&grant.id, TierCap::read_only());
    let c = connect(&u.h, &token).await;
    let who = call(&c, "whoami", json!({})).await;
    assert!(!who.is_error, "{}", who.body);
    assert_eq!(who.body["kind"], "agent");
    assert_eq!(who.body["actor"], grant.actor());
    assert_eq!(who.body["workspace"], u.person.workspace.as_str());
    assert_eq!(who.body["tiers"], json!(["read"]));
}

#[tokio::test]
async fn a_revoke_is_effective_on_the_next_call_of_the_same_token() {
    let u = up(TierMode::Off).await;
    let token = u.token();
    let _ = u.initialize(&token).await;
    let grant = u.grant();
    u.approve(&grant.id, TierCap::read_only());
    assert_eq!(u.initialize(&token).await.status, 200);

    u.store
        .lock()
        .unwrap()
        .revoke_grant(&u.person.person.id, &grant.id, now_ms())
        .unwrap();
    let r = u.initialize(&token).await;
    assert_eq!(r.status, 403, "{r:?}");
    assert_eq!(r.json()["error"]["code"], "grant_revoked");
    assert!(r.all("www-authenticate").is_empty(), "{r:?}");
    assert!(try_connect(&u.h, Some(&token)).await.is_err());
}

#[tokio::test]
async fn an_agents_call_is_logged_with_its_grant_and_a_revoked_grants_call_is_not_a_call() {
    // ADR-0022, slice 16a2: the call log joins to the grant by the id the actor carries.
    let u = up(TierMode::Off).await;
    let token = u.token();
    let _ = u.initialize(&token).await;
    let grant = u.grant();
    u.approve(&grant.id, TierCap::read_only());
    let c = connect(&u.h, &token).await;
    let tree = call(&c, "get_tree", json!({"file": "f"})).await;
    assert!(!tree.is_error, "{}", tree.body);

    let logged = u.h.spy.server.calls(50);
    let mine: Vec<_> = logged.iter().filter(|e| e.tool == "get_tree").collect();
    assert_eq!(mine.len(), 1, "{logged:?}");
    assert_eq!(mine[0].grant_id.as_deref(), Some(grant.id.as_str()));
    assert_eq!(mine[0].actor, grant.actor());
    assert_eq!(mine[0].workspace, u.person.workspace.as_str());

    // The person revokes: the next call is refused by the authenticator before there is a principal, so it is a
    // `grant_revoked` of the auth log and not a call of the call log.
    let before = u.h.spy.server.calls(500).len();
    u.store
        .lock()
        .unwrap()
        .revoke_grant(&u.person.person.id, &grant.id, now_ms())
        .unwrap();
    let r = u.initialize(&token).await;
    assert_eq!(r.json()["error"]["code"], "grant_revoked");
    assert_eq!(u.h.spy.server.calls(500).len(), before, "no entry for it");
}

#[tokio::test]
async fn a_person_is_not_an_agent_and_is_refused_on_mcp() {
    let u = up(TierMode::Off).await;
    let r = u.initialize(PERSON_TOKEN).await;
    assert_eq!(r.status, 403, "{r:?}");
    assert_eq!(r.json()["error"]["code"], "agent_required");
    assert!(r.all("www-authenticate").is_empty(), "{r:?}");
    assert!(try_connect(&u.h, Some(PERSON_TOKEN)).await.is_err());

    // A session cookie is no credential on `/mcp` at all: the route takes a bearer token only.
    let r = send(
        &u.h,
        "POST",
        "/mcp",
        &mcp_post(&[("cookie", "__Host-mf_sid=0123456789abcdef")]),
        Some(INITIALIZE),
    )
    .await;
    assert_eq!(r.status, 401, "{r:?}");
}

#[tokio::test]
async fn a_token_for_another_resource_is_a_401_with_the_invalid_token_challenge() {
    let u = up(TierMode::Off).await;
    let bad = u.idp.control().access_token(
        CLIENT,
        SUB,
        &["offline_access"],
        "http://127.0.0.1:8080/other",
    );
    let r = u.initialize(&bad).await;
    assert_eq!(r.status, 401, "{r:?}");
    let challenge = r.header("www-authenticate").expect("a challenge");
    assert!(challenge.contains("invalid_token"), "{challenge}");
    assert!(!r.body.contains(&bad), "{r:?}");
    assert!(
        u.store
            .lock()
            .unwrap()
            .grants_of(&u.person.person.id)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_provider_that_is_down_is_a_503_with_no_challenge_and_no_grant() {
    let u = up(TierMode::Off).await;
    let token = u.token();
    u.idp.control().set(Fault::Down, true);
    let r = u.initialize(&token).await;
    assert_eq!(r.status, 503, "{r:?}");
    assert_eq!(r.json()["error"]["code"], "unavailable");
    assert_eq!(r.json()["error"]["retryable"], true);
    assert!(r.all("www-authenticate").is_empty(), "{r:?}");
    assert!(
        u.store
            .lock()
            .unwrap()
            .grants_of(&u.person.person.id)
            .unwrap()
            .is_empty()
    );
}
