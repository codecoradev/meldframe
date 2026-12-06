//! The admin commands run against the store and the log of a [`World`], so that the same scenario runs over the memory
//! store and over Postgres.
#![allow(dead_code)]

use super::signin::{Browser, World};
use meldframe_http_oidc::AuthLog;
use meldframe_http_oidc::admin::{AdminError, execute, parse};
use meldframe_identity::{
    ClientId, GrantId, GrantTicket, IdentityStore, PersonId, Subject, TokenClaim,
};

pub const CLIENT: &str = "agent_client";

/// Runs `words` (the arguments after `admin`) at the world's time: the result and what was printed.
pub fn run<S, L>(w: &World<S, L>, words: &[&str]) -> (Result<(), AdminError>, String)
where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let args: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    let mut out = Vec::new();
    let result = match parse(&args) {
        Ok(command) => {
            let mut store = w.store.lock().unwrap();
            execute(
                &command,
                w.idp.issuer(),
                &mut *store,
                &*w.log,
                w.time.now() * 1000,
                &mut out,
            )
        }
        Err(error) => Err(error),
    };
    (result, String::from_utf8(out).unwrap())
}

/// The person a session cookie belongs to.
pub async fn person_of<S, L>(w: &World<S, L>, cookie: &str) -> PersonId
where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let principal = w.who(cookie).await.expect("a live session");
    PersonId::from_actor(principal.as_person().expect("a person").actor()).expect("a person id")
}

/// A pending grant of the agent client for the person who signs in as `sub`, made as a token of it would make it.
pub fn pending_grant<S, L>(w: &World<S, L>, sub: &str, seed: u8) -> GrantId
where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let claim = TokenClaim {
        subject: Subject::new(w.idp.issuer(), sub).unwrap(),
        client: ClientId::new(CLIENT).unwrap(),
        iat_ms: w.time.now() * 1000,
    };
    let ticket = GrantTicket {
        id: GrantId::from_entropy(&[seed; meldframe_identity::ID_ENTROPY]),
        name: Some("Claude".to_owned()),
    };
    let admitted = w
        .store
        .lock()
        .unwrap()
        .admit_token(&claim, &ticket, w.time.now() * 1000)
        .expect("a token is judged");
    assert!(
        matches!(
            admitted,
            meldframe_identity::Admission::Pending { created: true, .. }
        ),
        "{admitted:?}"
    );
    ticket.id
}

/// A browser that has signed in, with the cookie of its session.
pub async fn signed_in<S, L>(w: &World<S, L>) -> (Browser, String)
where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let mut b = Browser::new();
    let out = b.sign_in(w).await;
    assert_eq!(out.status, 303, "{}", out.body);
    let cookie = b.session(w).expect("a session cookie");
    (b, cookie)
}

use meldframe_auth::SessionLimits;
use meldframe_identity::{GrantState, SessionName};
use meldframe_identity_pg::EventKind;

/// `disable-person`, from a person who has two sessions and a pending grant: what it ends, what it writes, what a
/// running server still holds, and what a second run and an unknown person do. `rows` reads the events about a person.
pub async fn disable_scenario<S, L>(
    w: &World<S, L>,
    rows: impl Fn(&PersonId) -> Vec<(EventKind, String)>,
) where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let (_a, cookie_a) = signed_in(w).await;
    let (_b, cookie_b) = signed_in(w).await;
    let person = person_of(w, &cookie_a).await;
    let grant = pending_grant(w, "gh_person_1", 9);

    let (result, out) = run(w, &["disable-person", person.as_str()]);

    assert_eq!(result, Ok(()));
    assert!(out.contains("2 sessions ended, 1 grants revoked"), "{out}");
    assert!(
        out.contains("restart"),
        "the command says what it cannot do: {out}"
    );
    {
        let store = w.store.lock().unwrap();
        let now = w.time.now() * 1000;
        let limits = SessionLimits::default();
        for cookie in [&cookie_a, &cookie_b] {
            let found = store
                .find_session(&SessionName::of(cookie), now, &limits)
                .unwrap();
            assert!(
                found.is_none(),
                "the store has no live session of the person"
            );
        }
        assert!(store.person(&person).unwrap().unwrap().is_disabled());
        assert_eq!(
            store.grant(&grant).unwrap().unwrap().state,
            GrantState::Revoked
        );
    }
    let written = rows(&person);
    let count = |kind| {
        written
            .iter()
            .filter(|(k, c)| *k == kind && c == "person_disabled")
            .count()
    };
    assert_eq!(count(EventKind::SignOut), 1, "{written:?}");
    assert_eq!(count(EventKind::GrantRevoked), 1, "{written:?}");

    // The known gap: this process indexed the session of `cookie_a` when it looked it up, and a command from another
    // process cannot reach that index; the session that was never looked up is refused, as the store says.
    assert!(
        w.who(&cookie_a).await.is_some(),
        "an indexed session lives until its limit or a restart"
    );
    assert!(w.who(&cookie_b).await.is_none());

    // A person who is disabled does not sign in again.
    let mut again = Browser::new();
    let out = again.sign_in(w).await;
    assert!(out.login_error().is_some(), "{}", out.body);
    assert!(again.session(w).is_none());

    // A second run changes nothing and writes nothing.
    let before = rows(&person).len();
    let (result, out) = run(w, &["disable-person", person.as_str()]);
    assert_eq!(result, Ok(()));
    assert!(out.contains("0 sessions ended, 0 grants revoked"), "{out}");
    assert!(!out.contains("restart"));
    assert_eq!(rows(&person).len(), before);

    // A person who is not there.
    let nobody = PersonId::from_entropy(&[1; meldframe_identity::ID_ENTROPY]);
    let (result, _) = run(w, &["disable-person", nobody.as_str()]);
    assert_eq!(result, Err(AdminError::NoSuchPerson));
}

/// `list-refused` and `allow-subject`, on a server that admits only the allow-list: a refused sign-in is listed with its
/// subject, and once the subject is allowed its next sign-in makes the person.
pub async fn refused_scenario<S, L>(w: &World<S, L>)
where
    S: IdentityStore + Send + 'static,
    L: AuthLog,
{
    let mut b = Browser::new();
    let out = b.sign_in(w).await;
    assert!(
        out.login_error().is_some(),
        "an empty allow-list admits nobody"
    );

    let (result, out) = run(w, &["list-refused"]);
    assert_eq!(result, Ok(()));
    let first = out.lines().next().unwrap_or("");
    assert!(first.ends_with("\tgh_person_1"), "{out}");
    assert!(out.contains("1 refused subjects"), "{out}");

    let (result, out) = run(w, &["allow-subject", "gh_person_1"]);
    assert_eq!(result, Ok(()));
    assert!(out.starts_with("allowed"), "{out}");
    // Idempotent.
    assert_eq!(run(w, &["allow-subject", "gh_person_1"]).0, Ok(()));

    let mut c = Browser::new();
    let out = c.sign_in(w).await;
    assert_eq!(out.status, 303, "{}", out.body);
    assert!(c.session(w).is_some(), "the allowed subject signs in");
}
