//! The sign-in routes against the fake provider: the login that works, and every way a login is refused. The router is
//! called in process; the provider is a real socket on loopback; the store is the memory adapter.

mod common;

use common::signin::*;
use meldframe_fake_idp::{Fault, Person};
use meldframe_identity::SignupPolicy;
use meldframe_identity_pg::EventKind;
use meldframe_principal::Kind;

#[tokio::test]
async fn a_new_person_signs_in_and_the_cookie_is_a_session_of_that_person() {
    let w = world().await;
    let mut b = Browser::new();
    let out = b.sign_in(&w).await;
    assert_eq!((out.status, out.location()), (303, "/"));
    let cookie = b.session(&w).expect("a session cookie");
    let person = w.who(&cookie).await.expect("the cookie is a session");
    assert_eq!(person.kind(), Kind::Person);
    assert!(
        person
            .as_person()
            .unwrap()
            .actor()
            .starts_with("person:per_")
    );
    assert!(person.as_person().unwrap().workspace().starts_with("ws_"));
    // The login cookie is spent and the browser holds nothing of the attempt.
    assert!(b.cookie(w.public.login_cookie()).is_none());
    let events = w.log.events();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].kind, events[0].code.as_str()),
        (EventKind::SignIn, "signed_up")
    );
    assert!(
        events[0].subject.is_none(),
        "a good sign-in holds no subject"
    );
}

#[tokio::test]
async fn the_same_subject_signs_in_as_the_same_person_and_the_old_session_ends() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let first = b.session(&w).unwrap();
    let who = w.who(&first).await.unwrap();
    b.sign_in(&w).await;
    let second = b.session(&w).unwrap();
    assert_ne!(first, second);
    let again = w.who(&second).await.unwrap();
    assert_eq!(
        who.as_person().unwrap().actor(),
        again.as_person().unwrap().actor()
    );
    assert!(
        w.who(&first).await.is_none(),
        "the session the browser had ended"
    );
    let codes: Vec<_> = w.log.events().iter().map(|e| e.code.clone()).collect();
    // Slice 12: the session the sign-in replaced is a row of its own, so a person reading their history sees it end.
    assert_eq!(codes, ["signed_up", "signed_in", "replaced_by_sign_in"]);
}

#[tokio::test]
async fn an_allow_listed_subject_signs_in_and_a_person_the_provider_names_is_a_different_person() {
    let w = start(Setup::new(SignupPolicy::Allowlist)).await;
    w.allow(PERSON);
    let mut a = Browser::at("10.0.0.1:1");
    assert_eq!(a.sign_in(&w).await.location(), "/");
    let first = w.who(&a.session(&w).unwrap()).await.unwrap();
    w.allow("gh_person_2");
    w.idp.control().person(Some(Person {
        sub: "gh_person_2".into(),
        name: "Other".into(),
    }));
    let mut b = Browser::at("10.0.0.2:1");
    assert_eq!(b.sign_in(&w).await.location(), "/");
    let second = w.who(&b.session(&w).unwrap()).await.unwrap();
    assert_ne!(
        first.as_person().unwrap().actor(),
        second.as_person().unwrap().actor()
    );
    assert_ne!(
        first.as_person().unwrap().workspace(),
        second.as_person().unwrap().workspace(),
        "each person has a workspace of their own"
    );
}

#[tokio::test]
async fn a_subject_who_is_not_listed_is_refused_and_the_refusal_is_recorded_once_a_day() {
    let w = start(Setup::new(SignupPolicy::Allowlist)).await;
    let mut b = Browser::new();
    let out = b.sign_in(&w).await;
    assert_eq!(out.login_error().as_deref(), Some("signup_closed"));
    assert!(b.session(&w).is_none());
    assert!(out.cookie(w.public.session_cookie()).is_none());
    let events = w.log.events();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (
            events[0].kind,
            events[0].code.as_str(),
            events[0].subject.as_deref()
        ),
        (EventKind::SignInRefused, "signup_closed", Some(PERSON))
    );
    assert!(events[0].person.is_none());
    // The same subject again the same day adds no row (the store's bound on a flood of refusals).
    b.sign_in(&w).await;
    assert_eq!(w.log.events().len(), 1);
    // A person at the cap of an open sign-up is told the same, with a code of its own in the log.
    let full = start(Setup::new(SignupPolicy::Open { max_people: 1 })).await;
    let mut first = Browser::at("10.0.0.1:1");
    assert_eq!(first.sign_in(&full).await.location(), "/");
    full.idp.control().person(Some(Person {
        sub: "gh_person_2".into(),
        name: "Second".into(),
    }));
    let mut second = Browser::at("10.0.0.2:1");
    let out = second.sign_in(&full).await;
    assert_eq!(out.login_error().as_deref(), Some("signup_closed"));
    assert_eq!(full.log.events().last().unwrap().code, "people_full");
}

#[tokio::test]
async fn a_disabled_person_is_refused_as_signup_closed_with_their_own_code_in_the_log() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let person = w.who(&b.session(&w).unwrap()).await.unwrap();
    let id = meldframe_identity::PersonId::from_actor(person.as_person().unwrap().actor()).unwrap();
    {
        use meldframe_identity::IdentityStore;
        w.store
            .lock()
            .unwrap()
            .disable(&id, w.time.now() * 1000)
            .unwrap();
    }
    let mut again = Browser::at("10.0.0.9:1");
    let out = again.sign_in(&w).await;
    assert_eq!(out.login_error().as_deref(), Some("signup_closed"));
    assert!(again.session(&w).is_none());
    assert_eq!(w.log.events().last().unwrap().code, "person_disabled");
}

#[tokio::test]
async fn a_person_who_says_no_at_the_provider_is_sent_back_cancelled() {
    let w = world().await;
    w.idp.control().person(None);
    let mut b = Browser::new();
    let out = b.sign_in(&w).await;
    assert_eq!(out.login_error().as_deref(), Some("cancelled"));
    assert!(b.session(&w).is_none() && b.cookie(w.public.login_cookie()).is_none());
}

#[tokio::test]
async fn return_to_is_a_path_of_this_origin_and_anything_else_is_the_root() {
    let w = world().await;
    let mut b = Browser::new();
    let out = b
        .sign_in_to(&w, "/v1/auth/login?return_to=%2Fdesigns%2F1%3Ftab%3Da")
        .await;
    assert_eq!(out.location(), "/designs/1?tab=a");
    for (n, evil) in [
        "https%3A%2F%2Fevil.example",
        "%2F%2Fevil.example",
        "%2F%5Cevil.example",
        "evil",
    ]
    .iter()
    .enumerate()
    {
        let mut b = Browser::at(&format!("10.0.2.{n}:1"));
        let out = b
            .sign_in_to(&w, &format!("/v1/auth/login?return_to={evil}"))
            .await;
        assert_eq!(out.location(), "/", "{evil}");
    }
    // Two of them are not resolved to one: the root.
    let mut b = Browser::at("10.0.3.1:1");
    let out = b
        .sign_in_to(&w, "/v1/auth/login?return_to=%2Fa&return_to=%2Fb")
        .await;
    assert_eq!(out.location(), "/");
}

#[tokio::test]
async fn a_state_that_is_not_the_one_sent_is_refused_and_the_attempt_is_spent() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    let cookie = b.cookie(w.public.login_cookie()).unwrap().to_owned();
    let wrong = "x".repeat(43);
    let out = b.get(&w, &set_param(&back, "state", &wrong)).await;
    assert_eq!(out.login_error().as_deref(), Some("state"));
    assert!(b.session(&w).is_none());
    assert!(
        b.cookie(w.public.login_cookie()).is_none(),
        "the refusal cleared the login cookie"
    );
    // The attempt went with that callback: the right state, with a copy of the cookie, finds nothing.
    let mut copy = Browser::at("10.0.0.8:1");
    copy.jar.insert(w.public.login_cookie().to_owned(), cookie);
    let out = copy.get(&w, &back).await;
    assert_eq!(out.login_error().as_deref(), Some("expired"));
}

#[tokio::test]
async fn a_repeated_state_code_or_iss_is_refused_before_the_provider_is_asked() {
    let w = world().await;
    for (n, (name, code)) in [("state", "state"), ("code", "exchange"), ("iss", "issuer")]
        .into_iter()
        .enumerate()
    {
        let mut b = Browser::at(&format!("10.0.4.{n}:1"));
        let url = b.begin(&w, LOGIN).await;
        let back = w.authorize(&url).await;
        let before = w.client.requests_made();
        let repeated = add_param(&back, name, &param(&back, name));
        let out = b.get(&w, &repeated).await;
        assert_eq!(out.login_error().as_deref(), Some(code), "{name}");
        assert_eq!(
            w.client.requests_made(),
            before,
            "{name}: nothing was asked of the provider"
        );
        assert!(b.session(&w).is_none());
    }
}

#[tokio::test]
async fn a_query_over_the_bounds_or_that_does_not_decode_is_refused() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    for (n, bad) in [
        set_param(&back, "state", &"s".repeat(513)),
        set_param(&back, "code", &"c".repeat(513)),
        format!("{CALLBACK}?x={}", "a".repeat(5000)),
        format!("{CALLBACK}?state=%ff"),
    ]
    .iter()
    .enumerate()
    {
        let mut other = Browser::at(&format!("10.0.5.{n}:1"));
        let out = other.get(&w, bad).await;
        assert!(out.login_error().is_some(), "{n}");
        assert!(other.session(&w).is_none());
    }
}

#[tokio::test]
async fn an_attempt_older_than_ten_minutes_is_expired_and_the_provider_is_not_asked() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    w.time.advance(601);
    let before = w.client.requests_made();
    let out = b.get(&w, &back).await;
    assert_eq!(out.login_error().as_deref(), Some("expired"));
    assert_eq!(w.client.requests_made(), before);
    assert!(b.session(&w).is_none());
}

#[tokio::test]
async fn a_callback_without_the_login_cookie_is_expired() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    let mut stranger = Browser::at("10.0.0.50:1");
    let out = stranger.get(&w, &back).await;
    assert_eq!(out.login_error().as_deref(), Some("expired"));
    // The browser that began the login can still finish it: a stranger's call spent nothing.
    assert_eq!(b.get(&w, &back).await.location(), "/");
}

#[tokio::test]
async fn a_callback_is_single_use() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    let cookie = b.cookie(w.public.login_cookie()).unwrap().to_owned();
    assert_eq!(b.get(&w, &back).await.location(), "/");
    let before = w.client.requests_made();
    // The same callback with the same login cookie, from a browser that kept a copy.
    let mut thief = Browser::at("10.0.0.51:1");
    thief.jar.insert(w.public.login_cookie().to_owned(), cookie);
    let out = thief.get(&w, &back).await;
    assert_eq!(out.login_error().as_deref(), Some("expired"));
    assert_eq!(
        w.client.requests_made(),
        before,
        "the code was not redeemed twice"
    );
    assert!(thief.session(&w).is_none());
}

#[tokio::test]
async fn two_callbacks_at_once_make_one_session() {
    let w = std::sync::Arc::new(world().await);
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    let cookie = b.cookie(w.public.login_cookie()).unwrap().to_owned();
    let mut tasks = Vec::new();
    for n in 0..4 {
        let w = w.clone();
        let back = back.clone();
        let cookie = cookie.clone();
        tasks.push(tokio::spawn(async move {
            let mut racer = Browser::at(&format!("10.0.6.{n}:1"));
            racer.jar.insert(w.public.login_cookie().to_owned(), cookie);
            racer.get(&w, &back).await.location().to_owned()
        }));
    }
    let mut roots = 0;
    for t in tasks {
        if t.await.unwrap() == "/" {
            roots += 1;
        }
    }
    assert_eq!(
        roots, 1,
        "one callback signed in, the others found no attempt"
    );
}

#[tokio::test]
async fn a_code_and_state_of_another_browsers_login_are_a_state_mismatch() {
    let w = world().await;
    let mut victim = Browser::at("10.0.0.60:1");
    let mut attacker = Browser::at("10.0.0.61:1");
    // The attacker logs in at the provider and hands the victim the callback it got.
    let attacker_url = attacker.begin(&w, LOGIN).await;
    let attackers_back = w.authorize(&attacker_url).await;
    victim.begin(&w, LOGIN).await;
    let out = victim.get(&w, &attackers_back).await;
    assert_eq!(out.login_error().as_deref(), Some("state"));
    assert!(victim.session(&w).is_none());
}

#[tokio::test]
async fn a_provider_that_is_down_is_unavailable_at_the_start_and_no_login_is_begun() {
    let w = world().await;
    w.idp.control().set(Fault::Down, true);
    let mut b = Browser::new();
    let out = b.get(&w, LOGIN).await;
    assert_eq!(out.login_error().as_deref(), Some("unavailable"));
    assert!(
        out.cookie(w.public.login_cookie()).is_none(),
        "no login was begun"
    );
    // The client backs off for a few seconds and then asks again: the provider is back and the login works.
    w.idp.control().set(Fault::Down, false);
    w.time.advance(meldframe_http_oidc::FIRST_RETRY_SECS + 1);
    assert_eq!(b.sign_in(&w).await.location(), "/");
}

#[tokio::test]
async fn a_provider_that_goes_down_after_the_redirect_is_unavailable_at_the_callback() {
    for fault in [Fault::Down, Fault::Empty500] {
        let w = world().await;
        let mut b = Browser::new();
        let url = b.begin(&w, LOGIN).await;
        let back = w.authorize(&url).await;
        w.idp.control().set(fault, true);
        let out = b.get(&w, &back).await;
        assert_eq!(
            out.login_error().as_deref(),
            Some("unavailable"),
            "{fault:?}"
        );
        assert!(b.session(&w).is_none(), "{fault:?}");
        assert!(w.log.events().is_empty(), "an outage is nobody's refusal");
    }
}

#[tokio::test]
async fn a_token_that_breaks_a_rule_is_refused_as_token() {
    for fault in [
        Fault::WrongAudience,
        Fault::Expired,
        Fault::BadSignature,
        Fault::WrongType,
    ] {
        let w = world().await;
        let mut b = Browser::new();
        let url = b.begin(&w, LOGIN).await;
        let back = w.authorize(&url).await;
        w.idp.control().set(fault, true);
        let out = b.get(&w, &back).await;
        assert_eq!(out.login_error().as_deref(), Some("token"), "{fault:?}");
        assert!(b.session(&w).is_none(), "{fault:?}");
        assert!(w.log.events().is_empty(), "{fault:?}");
    }
}

#[tokio::test]
async fn a_response_that_names_another_issuer_is_refused_before_the_exchange() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    w.idp.control().set(Fault::WrongIssuer, true);
    let back = w.authorize(&url).await;
    let before = w.client.requests_made();
    let out = b.get(&w, &back).await;
    assert_eq!(out.login_error().as_deref(), Some("issuer"));
    assert_eq!(w.client.requests_made(), before);
}

#[tokio::test]
async fn a_response_with_no_iss_is_refused_where_the_provider_says_it_sends_one() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = drop_param(&w.authorize(&url).await, "iss");
    assert_eq!(
        b.get(&w, &back).await.login_error().as_deref(),
        Some("issuer")
    );
}

#[tokio::test]
async fn a_nonce_that_is_not_the_attempts_makes_the_token_refused() {
    use meldframe_identity::{AttemptName, IdentityStore, NewLoginAttempt, ReturnTo};
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    // Swap the stored nonce for another well-formed one: the ID token the provider writes carries the original.
    let name = AttemptName::of(b.cookie(w.public.login_cookie()).unwrap());
    {
        let mut store = w.store.lock().unwrap();
        let old = store.take_login(&name).unwrap().unwrap();
        use base64::Engine as _;
        let other =
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(std::array::from_fn::<u8, 32, _>(|i| (i * 5 + 9) as u8));
        let swapped =
            NewLoginAttempt::new(old.state(), &other, old.verifier(), ReturnTo::root()).unwrap();
        store.begin_login(&name, swapped, old.created_ms()).unwrap();
    }
    let out = b.get(&w, &back).await;
    assert_eq!(out.login_error().as_deref(), Some("token"));
    assert!(b.session(&w).is_none());
}

#[tokio::test]
async fn the_eleventh_session_of_a_person_ends_the_oldest_at_once() {
    let w = world().await;
    let mut first = None;
    for n in 0..11 {
        let mut b = Browser::at(&format!("10.0.7.{n}:1"));
        assert_eq!(b.sign_in(&w).await.location(), "/", "{n}");
        let cookie = b.session(&w).unwrap();
        // Make the sessions differ in age so that "the oldest" is the first.
        w.time.advance(1);
        if n == 0 {
            assert!(w.who(&cookie).await.is_some());
            first = Some(cookie);
        }
    }
    assert!(
        w.who(&first.unwrap()).await.is_none(),
        "evicted and revoked in the index"
    );
}

#[tokio::test]
async fn a_head_request_reaches_neither_route_and_spends_no_attempt() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    for target in [LOGIN, back.as_str()] {
        let req = b.request("HEAD", target, &[]);
        let out = b.send(&w, req).await;
        assert_eq!(out.status, 405, "{target}");
        assert_eq!(out.header("cache-control"), Some("no-store"));
    }
    assert_eq!(
        b.get(&w, &back).await.location(),
        "/",
        "the attempt was still there"
    );
}
