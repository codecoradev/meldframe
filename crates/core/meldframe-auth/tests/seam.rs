//! The authentication seam (ADR-0022): an authenticator that is unavailable, the development tokens that are always
//! ready, and the shapes of a credential and an identity.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{AuthError, AuthFuture, Authenticator, Credential, DevTokens, Identity};
use meldframe_principal::{ClientKind, Kind, Principal};
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

const TOKEN: &str = "tok-one-1-abcdefgh";
const OTHER: &str = "tok-two-2-abcdefgh";

/// Drives a future that needs no runtime: every future of this seam is ready or says so in one poll.
fn now<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    match f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("the future was not ready"),
    }
}

/// An identity provider that cannot be reached.
struct Down;

impl Authenticator for Down {
    fn authenticate<'a>(&'a self, _: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(async {
            Err(AuthError::Unavailable(
                "the key set is not reachable".into(),
            ))
        })
    }
}

fn dev() -> DevTokens {
    DevTokens::parse(&format!("{TOKEN}:ws_1:agent:a,{OTHER}:ws_2:agent:b")).unwrap()
}

#[test]
fn an_authenticator_can_say_it_is_unavailable() {
    let auth: Arc<dyn Authenticator> = Arc::new(Down);
    let answer = now(auth.authenticate(Credential::bearer(TOKEN)));
    assert_eq!(
        answer.unwrap_err(),
        AuthError::Unavailable("the key set is not reachable".into())
    );
}

/// The two answers a caller must tell apart (an outage is retryable and keeps a good credential, a wrong credential
/// is not): they are different values, the reason of an outage is kept for the log and a wrong credential has none.
/// What a caller is told for each (503 and 401) is `meldframe-http`'s mapping, tested there.
#[test]
fn unavailable_and_unauthenticated_differ_and_only_the_outage_has_a_reason() {
    let down = AuthError::Unavailable("db down".into());
    assert_ne!(down, AuthError::Unauthenticated);
    assert_ne!(down, AuthError::Unavailable("other".into()));
    assert!(down.to_string().contains("db down"), "{down}");
    let plain = AuthError::Unauthenticated.to_string();
    assert!(!plain.is_empty() && !plain.contains("down"), "{plain}");
}

/// The seam is driven from tasks that move between threads: its future must be `Send`, checked by the compiler.
#[test]
fn the_future_of_the_seam_is_send() {
    fn is_send<T: Send>(_: &T) {}
    let t = dev();
    is_send(&t.authenticate(Credential::bearer(TOKEN)));
    is_send(&Down.authenticate(Credential::bearer(TOKEN)));
    let boxed: AuthFuture<'_> = Box::pin(async { Err(AuthError::Unauthenticated) });
    is_send(&boxed);
}

#[test]
fn a_dev_token_is_an_identity_that_is_ready_at_once() {
    let t = dev();
    let who = now(t.authenticate(Credential::bearer(TOKEN))).unwrap();
    assert_eq!(who.principal(), &Principal::new("ws_1", "agent:a"));
    let who = now(t.authenticate(Credential::bearer(OTHER))).unwrap();
    assert_eq!(who.into_principal(), Principal::new("ws_2", "agent:b"));
}

/// Anything the table does not hold is a wrong credential, never an outage, so a client is told to fix it and not to
/// retry: a near miss, an empty token, a blank one and a token that is only a prefix of a good one.
#[test]
fn an_unknown_token_is_unauthenticated_and_never_unavailable() {
    let t = dev();
    for token in ["nope", "tok-one-1-abcdefg", "tok-one-1-abcdefghi", "", " "] {
        let err = now(t.authenticate(Credential::bearer(token))).unwrap_err();
        assert_eq!(err, AuthError::Unauthenticated, "{token:?}");
    }
}

#[test]
fn the_seam_is_reached_through_a_box_a_reference_and_a_fixture() {
    struct Fixed(Principal);
    impl Authenticator for Fixed {
        fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
            let answer = (credential.as_bearer() == Some("fixed"))
                .then(|| Identity::new(self.0.clone()))
                .ok_or(AuthError::Unauthenticated);
            Box::pin(std::future::ready(answer))
        }
    }
    let boxed: Arc<dyn Authenticator> = Arc::new(dev());
    let who = now(boxed.authenticate(Credential::bearer(TOKEN))).unwrap();
    assert_eq!(who.principal().workspace, "ws_1");
    let by_ref: &dyn Authenticator = &*boxed;
    assert!(now(by_ref.authenticate(Credential::bearer("nope"))).is_err());
    let f = Fixed(Principal::new("ws_9", "agent:f"));
    assert!(now(f.authenticate(Credential::bearer("fixed"))).is_ok());
    assert!(now(f.authenticate(Credential::bearer("other"))).is_err());
}

/// A token is an agent unless the table says what client it is, and the
/// client kind of the table reaches the identity. Nothing here builds a person.
#[test]
fn the_identity_keeps_the_kind_and_the_client_of_the_credential() {
    let t = dev().with_kinds(&format!("{OTHER}=web")).unwrap();
    let a = now(t.authenticate(Credential::bearer(TOKEN))).unwrap();
    assert_eq!(a.principal().kind(), Kind::Agent);
    assert_eq!(a.principal().client_kind(), ClientKind::Agent);
    let b = now(t.authenticate(Credential::bearer(OTHER))).unwrap();
    assert_eq!(b.principal().kind(), Kind::Agent);
    assert_eq!(b.principal().client_kind(), ClientKind::Web);
}

/// The table of development tokens knows bearer tokens only: a session cookie, even one whose text is a listed token,
/// is a wrong credential for it and never an outage.
#[test]
fn the_dev_tokens_refuse_a_session_cookie() {
    let t = dev();
    for value in [TOKEN, OTHER, "nope"] {
        let err = now(t.authenticate(Credential::cookie(value))).unwrap_err();
        assert_eq!(err, AuthError::Unauthenticated, "{value:?}");
    }
}

/// A cookie credential is a cookie and not a bearer token, and the two accessors say so.
#[test]
fn a_credential_is_one_kind_or_the_other() {
    let b = Credential::bearer("tok");
    let c = Credential::cookie("sid");
    assert_eq!((b.as_bearer(), b.as_cookie()), (Some("tok"), None));
    assert_eq!((c.as_bearer(), c.as_cookie()), (None, Some("sid")));
}

#[test]
fn a_cookie_credential_never_prints_its_text_either() {
    let secret = "secret-session-0123456789";
    let c = Credential::cookie(secret);
    for shown in [format!("{c:?}"), format!("{c:#?}")] {
        assert!(
            !shown.contains("secret") && shown.contains("Cookie"),
            "{shown}"
        );
    }
}

#[test]
fn a_credential_never_prints_its_text() {
    let secret = "secret-bearer-0123456789";
    let c = Credential::bearer(secret);
    for shown in [format!("{c:?}"), format!("{c:#?}")] {
        assert!(
            !shown.contains(secret) && !shown.contains("secret"),
            "{shown}"
        );
        assert!(shown.contains("Bearer"), "{shown}");
    }
    assert_eq!(c.as_bearer(), Some(secret));
    // A copy of a credential is a view of the same text, not a second owner of it.
    let copy = c;
    assert_eq!(copy.as_bearer(), c.as_bearer());
}

#[test]
fn nothing_an_answer_prints_holds_the_token() {
    let t = dev();
    let ok = now(t.authenticate(Credential::bearer(TOKEN)));
    let bad = now(t.authenticate(Credential::bearer("secret-unknown-token")));
    for shown in [format!("{ok:?}"), format!("{bad:?}"), format!("{t:?}")] {
        assert!(
            !shown.contains(TOKEN) && !shown.contains("secret-unknown-token"),
            "{shown}"
        );
    }
}

#[test]
fn an_identity_is_a_principal_and_nothing_else_for_now() {
    let p = Principal::new("ws_1", "agent:a");
    let id = Identity::new(p.clone());
    assert_eq!(id.principal(), &p);
    assert_eq!(Identity::from(p.clone()).into_principal(), p);
}

#[test]
fn the_error_is_an_error() {
    fn is_error<E: std::error::Error + Send + Sync + 'static>(_: &E) {}
    is_error(&AuthError::Unauthenticated);
}
