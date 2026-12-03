//! The asynchronous authentication seam (ADR-0022, slice 2a): an authenticator that is unavailable, the adapter that
//! makes every synchronous one asynchronous, and the shapes of a credential and an identity.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{
    AsyncAuthenticator, AuthError, AuthFuture, Authenticator, Credential, DevTokens, Identity,
};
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

/// An identity provider that cannot be reached: the only answer that the old seam could not give.
struct Down;

impl AsyncAuthenticator for Down {
    fn authenticate_async<'a>(&'a self, _: Credential<'a>) -> AuthFuture<'a> {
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
    let auth: Arc<dyn AsyncAuthenticator> = Arc::new(Down);
    let answer = now(auth.authenticate_async(Credential::bearer(TOKEN)));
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
    is_send(&t.authenticate_async(Credential::bearer(TOKEN)));
    is_send(&Down.authenticate_async(Credential::bearer(TOKEN)));
    let boxed: AuthFuture<'_> = Box::pin(async { Err(AuthError::Unauthenticated) });
    is_send(&boxed);
}

#[test]
fn a_synchronous_authenticator_is_an_asynchronous_one() {
    let t = dev();
    let who = now(t.authenticate_async(Credential::bearer(TOKEN))).unwrap();
    assert_eq!(who.principal(), &Principal::new("ws_1", "agent:a"));
    let who = now(t.authenticate_async(Credential::bearer(OTHER))).unwrap();
    assert_eq!(who.into_principal(), Principal::new("ws_2", "agent:b"));
}

#[test]
fn the_adapter_answers_what_the_synchronous_one_answers() {
    let t = dev();
    for token in [TOKEN, OTHER, "tok-one-1-abcdefg", "", " "] {
        let old = t.authenticate(token);
        let new = now(t.authenticate_async(Credential::bearer(token)));
        match old {
            Some(p) => assert_eq!(new.unwrap().into_principal(), p, "{token:?}"),
            None => assert_eq!(new.unwrap_err(), AuthError::Unauthenticated, "{token:?}"),
        }
    }
}

#[test]
fn an_unknown_token_is_unauthenticated_and_never_unavailable() {
    let t = dev();
    let err = now(t.authenticate_async(Credential::bearer("nope"))).unwrap_err();
    assert_eq!(err, AuthError::Unauthenticated);
}

#[test]
fn the_adapter_reaches_a_boxed_synchronous_authenticator() {
    let boxed: Arc<dyn Authenticator> = Arc::new(dev());
    let who = now(boxed.authenticate_async(Credential::bearer(TOKEN))).unwrap();
    assert_eq!(who.principal().workspace, "ws_1");
    let by_ref: &dyn Authenticator = &*boxed;
    assert!(now(by_ref.authenticate_async(Credential::bearer("nope"))).is_err());
}

#[test]
fn any_type_with_the_synchronous_trait_gets_the_adapter() {
    struct Fixed(Principal);
    impl Authenticator for Fixed {
        fn authenticate(&self, token: &str) -> Option<Principal> {
            (token == "fixed").then(|| self.0.clone())
        }
    }
    let f = Fixed(Principal::new("ws_9", "agent:f"));
    assert!(now(f.authenticate_async(Credential::bearer("fixed"))).is_ok());
    assert!(now(f.authenticate_async(Credential::bearer("other"))).is_err());
}

/// The adapter changes nothing about the kind: a token is an agent unless the table says what client it is, and the
/// client kind of the table reaches the identity. Nothing here builds a person.
#[test]
fn the_identity_keeps_the_kind_and_the_client_of_the_credential() {
    let t = dev().with_kinds(&format!("{OTHER}=web")).unwrap();
    let a = now(t.authenticate_async(Credential::bearer(TOKEN))).unwrap();
    assert_eq!(a.principal().kind(), Kind::Agent);
    assert_eq!(a.principal().client_kind(), ClientKind::Agent);
    let b = now(t.authenticate_async(Credential::bearer(OTHER))).unwrap();
    assert_eq!(b.principal().kind(), Kind::Agent);
    assert_eq!(b.principal().client_kind(), ClientKind::Web);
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
    let ok = now(t.authenticate_async(Credential::bearer(TOKEN)));
    let bad = now(t.authenticate_async(Credential::bearer("secret-unknown-token")));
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
