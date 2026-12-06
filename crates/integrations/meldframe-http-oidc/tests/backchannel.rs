//! `POST /v1/auth/backchannel-logout` (ADR-0022, slice 12): the provider says that a person's sign-in there ended. The
//! fake provider writes the tokens and posts them over a real socket to the sign-out router; the sessions it names end,
//! in the store and in the authenticator, and every token that breaks a rule of `meldframe-oidc` ends nothing.

mod common;

use common::WEB;
use common::signin::*;
use common::signout::*;
use meldframe_fake_idp::{Fault, Person};
use meldframe_http_oidc::SignOutConfig;
use meldframe_identity_pg::EventKind;

const PERSON_SUB: &str = "gh_person_1";

async fn signed_in(r: &Rig) -> (Browser, String) {
    let mut b = Browser::new();
    let out = b.sign_in(&r.w).await;
    assert_eq!(out.status, 303, "{}", out.body);
    let cookie = b.session(&r.w).expect("a session cookie");
    assert!(r.live(&cookie).await);
    (b, cookie)
}

async fn deliver(r: &Rig, sub: Option<&str>, sid: Option<&str>) -> Option<u16> {
    let delivery = r.w.idp.control().deliver_logout(WEB, sub, sid).await;
    delivery.expect("something was tried").status
}

#[tokio::test]
async fn the_provider_signing_the_person_out_ends_every_session_they_have_here() {
    let r = rig().await;
    let (_a, cookie_a) = signed_in(&r).await;
    let (_b, cookie_b) = signed_in(&r).await;

    let statuses = r.end_at_provider().await;

    assert_eq!(
        statuses,
        [Some(200), Some(200)],
        "one token for each sign-in"
    );
    assert!(!r.live(&cookie_a).await);
    assert!(!r.live(&cookie_b).await);
    let codes = r.codes(EventKind::BackChannelEnd);
    assert_eq!(
        codes,
        ["ended", "ended"],
        "each token names the sid of one sign-in"
    );
}

#[tokio::test]
async fn a_token_with_a_sid_ends_that_sign_in_and_no_other() {
    let r = rig().await;
    let (_a, cookie_a) = signed_in(&r).await;
    let (_b, cookie_b) = signed_in(&r).await;
    let (sid_a, sid_b) = (r.sid_of(&cookie_a).unwrap(), r.sid_of(&cookie_b).unwrap());
    assert_ne!(sid_a, sid_b);

    assert_eq!(deliver(&r, Some(PERSON_SUB), Some(&sid_a)).await, Some(200));
    assert!(!r.live(&cookie_a).await);
    assert!(r.live(&cookie_b).await, "the other sign-in is not named");

    assert_eq!(deliver(&r, None, Some(&sid_b)).await, Some(200));
    assert!(!r.live(&cookie_b).await, "a sid alone names its session");
}

#[tokio::test]
async fn a_sid_that_matches_nothing_fails_closed_to_every_session_of_the_subject() {
    let r = rig().await;
    let (_a, cookie_a) = signed_in(&r).await;
    let (_b, cookie_b) = signed_in(&r).await;

    assert_eq!(
        deliver(&r, Some(PERSON_SUB), Some("sid-nobody-has")).await,
        Some(200)
    );

    assert!(!r.live(&cookie_a).await);
    assert!(!r.live(&cookie_b).await);
}

#[tokio::test]
async fn a_sid_alone_that_matches_nothing_ends_nothing_and_is_still_a_200() {
    let r = rig().await;
    let (_a, cookie) = signed_in(&r).await;

    assert_eq!(deliver(&r, None, Some("sid-nobody-has")).await, Some(200));

    assert!(r.live(&cookie).await);
    assert_eq!(r.codes(EventKind::BackChannelEnd), ["no_session"]);
}

#[tokio::test]
async fn another_persons_sessions_are_not_touched() {
    let r = rig().await;
    let (_a, cookie_a) = signed_in(&r).await;
    r.w.idp.control().person(Some(Person {
        sub: "gh_person_2".to_owned(),
        name: "Other".to_owned(),
    }));
    let (_b, cookie_b) = signed_in(&r).await;

    assert_eq!(deliver(&r, Some(PERSON_SUB), None).await, Some(200));

    assert!(!r.live(&cookie_a).await);
    assert!(r.live(&cookie_b).await, "a token names one subject");
}

#[tokio::test]
async fn a_foreign_origin_and_a_cookie_change_nothing_about_a_refused_token() {
    let r = rig().await;
    let (a, cookie) = signed_in(&r).await;
    // The provider's own request carries no Origin and no cookie (every delivery above); a cookie and a foreign Origin
    // on a call are not read, and an ID token, which is signed by the same key, is still no logout token.
    let token = r.w.idp.control().id_token(WEB, PERSON_SUB, None);
    let mut req = r.provider_request(&token);
    req.headers_mut()
        .insert("origin", "https://evil.example".parse().unwrap());
    req.headers_mut()
        .insert("cookie", format!("__Host-mf_sid={cookie}").parse().unwrap());
    let out = r.send(req).await;
    assert_eq!(
        out.status, 400,
        "an ID token is not a logout token: {}",
        out.body
    );
    assert!(r.live(&cookie).await);
    drop(a);
}

#[tokio::test]
async fn a_token_that_breaks_a_rule_ends_nothing_and_is_a_400() {
    for fault in [
        Fault::Expired,
        Fault::WrongIssuer,
        Fault::WrongAudience,
        Fault::WrongType,
        Fault::BadSignature,
    ] {
        let r = rig().await;
        let (_a, cookie) = signed_in(&r).await;
        r.w.idp.control().set(fault, true);

        let status = deliver(&r, Some(PERSON_SUB), None).await;

        assert_eq!(status, Some(400), "{fault:?}");
        assert!(r.live(&cookie).await, "{fault:?} must end nothing");
        let codes = r.codes(EventKind::BackChannelEnd);
        assert_eq!(codes.len(), 1, "{fault:?}");
        assert!(codes[0].starts_with("refused_"), "{fault:?}: {codes:?}");
    }
}

#[tokio::test]
async fn a_token_from_a_clock_too_far_ahead_or_too_far_behind_ends_nothing() {
    for skew in [7200, -7200] {
        let r = rig().await;
        let (_a, cookie) = signed_in(&r).await;
        r.w.idp.control().skew(skew);

        assert_eq!(
            deliver(&r, Some(PERSON_SUB), None).await,
            Some(400),
            "{skew}"
        );
        assert!(r.live(&cookie).await, "{skew}");
    }
}

#[tokio::test]
async fn a_replayed_token_is_a_200_that_ends_nothing_more() {
    let r = rig().await;
    r.w.idp.control().set(Fault::ReplayedJti, true);
    let (_a, first) = signed_in(&r).await;
    assert_eq!(deliver(&r, Some(PERSON_SUB), None).await, Some(200));
    assert!(!r.live(&first).await);

    // The person signs in again; the provider's retry of the same token must not end this one.
    let (_b, second) = signed_in(&r).await;
    assert_eq!(deliver(&r, Some(PERSON_SUB), None).await, Some(200));

    assert!(r.live(&second).await, "a replay is not a second sign-out");
    assert_eq!(r.codes(EventKind::BackChannelEnd), ["ended", "replayed"]);
}

#[tokio::test]
async fn a_full_replay_set_fails_toward_sign_out() {
    let config = SignOutConfig {
        replay_capacity: 1,
        ..SignOutConfig::default()
    };
    let r = rig_with(Setup::open(), config).await;
    // The first token fills the set.
    assert_eq!(deliver(&r, Some("gh_nobody"), None).await, Some(200));
    let (_a, cookie) = signed_in(&r).await;

    assert_eq!(deliver(&r, Some(PERSON_SUB), None).await, Some(200));

    assert!(
        !r.live(&cookie).await,
        "a genuine, fresh token ends the sessions it names"
    );
    assert_eq!(
        r.codes(EventKind::BackChannelEnd),
        ["no_session", "ended_replay_set_full"]
    );
}

#[tokio::test]
async fn a_store_that_cannot_end_sessions_is_a_503_and_the_retry_is_a_first_delivery() {
    let r = rig().await;
    r.w.idp.control().set(Fault::ReplayedJti, true);
    let (_a, cookie) = signed_in(&r).await;
    poison(&r.w.store);

    let status = deliver(&r, Some(PERSON_SUB), None).await;
    assert_eq!(status, Some(503));
    heal(&r.w.store);
    assert!(
        r.live(&cookie).await,
        "nothing ended while the store was down"
    );

    // The provider retries the token (here the same `jti`): it was forgotten, so this is not a replay.
    let retry = deliver(&r, Some(PERSON_SUB), None).await;
    assert_eq!(retry, Some(200));
    assert!(!r.live(&cookie).await, "the retry ends the session");
    assert_eq!(r.codes(EventKind::BackChannelEnd), ["ended"]);
}

#[tokio::test]
async fn the_hostile_corpus_is_refused_and_ends_nothing() {
    let r = rig().await;
    let (_a, cookie) = signed_in(&r).await;
    let form = "application/x-www-form-urlencoded";
    let unsigned = {
        use base64::Engine as _;
        let part = |text: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text);
        format!(
            "{}.{}.",
            part(r#"{"alg":"none","typ":"logout+jwt"}"#),
            part(&format!(
                r#"{{"iss":"x","aud":"{WEB}","sub":"{PERSON_SUB}"}}"#
            ))
        )
    };
    let cases: Vec<(&str, Vec<u8>, u16)> = vec![
        ("text/plain", b"logout_token=a.b.c".to_vec(), 415),
        (
            "application/json",
            br#"{"logout_token":"a.b.c"}"#.to_vec(),
            415,
        ),
        (form, Vec::new(), 400),
        (form, b"logout_token=".to_vec(), 400),
        (form, b"other=a.b.c".to_vec(), 400),
        (form, b"logout_token=a.b.c&logout_token=d.e.f".to_vec(), 400),
        (form, b"logout_token=a.b.c&extra=1".to_vec(), 400),
        (form, b"logout_token=a.b.c&".to_vec(), 400),
        (form, "logout_token=é".as_bytes().to_vec(), 400),
        (form, b"logout_token=%C3%A9.%C3%A9.%C3%A9".to_vec(), 400),
        (form, b"logout_token=%00".to_vec(), 400),
        (form, b"logout_token=a.b.c".to_vec(), 400),
        (form, b"logout_token=not-a-jwt".to_vec(), 400),
        (form, format!("logout_token={unsigned}").into_bytes(), 400),
        (
            form,
            format!("logout_token={}", "a".repeat(9_000)).into_bytes(),
            413,
        ),
        (form, vec![b'a'; 1 << 16], 413),
    ];
    for (media, body, status) in cases {
        let shown = String::from_utf8_lossy(&body[..body.len().min(60)]).into_owned();
        let out = r.send(r.provider_raw(media, body)).await;
        assert_eq!(out.status, status, "{media} {shown}: {}", out.body);
        assert!(r.live(&cookie).await, "{shown} must end nothing");
    }
    // A chunked body declares no length.
    let mut chunked = r.provider_raw(form, b"logout_token=a.b.c".to_vec());
    chunked
        .headers_mut()
        .insert("transfer-encoding", "chunked".parse().unwrap());
    assert_eq!(r.send(chunked).await.status, 413);
    assert!(r.live(&cookie).await);
}

#[tokio::test]
async fn only_post_is_taken_and_every_answer_is_not_cached() {
    let r = rig().await;
    for method in ["GET", "HEAD", "PUT", "DELETE", "OPTIONS"] {
        let mut req = r.provider_raw("application/x-www-form-urlencoded", Vec::new());
        *req.method_mut() = method.parse().unwrap();
        let out = r.send(req).await;
        assert_eq!(out.status, 405, "{method}");
        assert_eq!(out.header("allow"), Some("POST"));
        assert_eq!(out.header("cache-control"), Some("no-store"));
    }
    let out = r.send(r.provider_request("a.b.c")).await;
    assert_eq!(out.header("cache-control"), Some("no-store"));
    assert_eq!(out.status, 400);
}

#[tokio::test]
async fn the_calls_of_one_address_are_limited_to_sixty_a_minute() {
    let r = rig().await;
    for n in 1..=60 {
        let out = r.send(r.provider_raw("text/plain", Vec::new())).await;
        assert_eq!(out.status, 415, "call {n}");
    }
    let out = r.send(r.provider_raw("text/plain", Vec::new())).await;
    assert_eq!(out.status, 429, "{}", out.body);
    assert!(out.header("retry-after").is_some());
}

#[tokio::test]
async fn refused_calls_write_a_bounded_number_of_rows() {
    let config = SignOutConfig {
        refused_rows_per_hour: 3,
        ..SignOutConfig::default()
    };
    let r = rig_with(Setup::open(), config).await;
    for _ in 0..20 {
        let out = r.send(r.provider_request("a.b.c")).await;
        assert_eq!(out.status, 400);
    }
    assert_eq!(
        r.rows(EventKind::BackChannelEnd).len(),
        3,
        "the rest were refused without a row"
    );
    // An hour later the bound is open again.
    r.w.time.advance(3601);
    r.send(r.provider_request("a.b.c")).await;
    assert_eq!(r.rows(EventKind::BackChannelEnd).len(), 4);
}

#[tokio::test]
async fn a_replay_of_a_genuine_token_cannot_fill_the_log_either() {
    let config = SignOutConfig {
        refused_rows_per_hour: 2,
        ..SignOutConfig::default()
    };
    let r = rig_with(Setup::open(), config).await;
    r.w.idp.control().set(Fault::ReplayedJti, true);
    for _ in 0..10 {
        assert_eq!(deliver(&r, Some(PERSON_SUB), None).await, Some(200));
    }
    let codes = r.codes(EventKind::BackChannelEnd);
    assert_eq!(codes, ["no_session", "replayed", "replayed"]);
}

#[tokio::test]
async fn nothing_in_an_answer_repeats_the_token_the_subject_or_the_issuer() {
    let r = rig().await;
    let (_a, _) = signed_in(&r).await;
    r.w.idp.control().set(Fault::WrongAudience, true);
    let token = r.w.idp.control().id_token(WEB, PERSON_SUB, None);
    let out = r.send(r.provider_request(&token)).await;
    let everything = format!("{} {:?}", out.body, out.headers);
    for secret in [token.as_str(), PERSON_SUB, r.w.idp.issuer(), WEB] {
        assert!(
            !everything.contains(secret),
            "{secret} leaked: {everything}"
        );
    }
}
