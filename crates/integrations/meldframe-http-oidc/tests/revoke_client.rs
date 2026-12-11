//! The grant revoke call of the client (ADR-0022, slice 16b) against the fake provider, which models Gatehouse's own
//! route (`POST /api/internal/oauth/grants/revoke` at the origin), and against a scripted stub for what the fake would
//! never say. The route is read from Gatehouse's source and not run against a live one.

mod common;

use common::agent::{PERSON, agent_tokens, refresh};
use common::stub::{self, Answer};
use common::*;
use meldframe_fake_idp::Fault;
use meldframe_http_oidc::{Cause, MAX_REPLY, OidcError, RevokeProblem, Settings};
use serde_json::json;
use std::time::Duration;

fn revoke_error(problem: RevokeProblem) -> OidcError {
    OidcError::Revoke(problem)
}

#[tokio::test]
async fn the_provider_that_removed_the_refresh_token_says_true_and_the_token_is_gone() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let tokens = agent_tokens(&idp).await;
    let refresh_token = tokens["refresh_token"].as_str().unwrap().to_owned();
    assert_eq!(client.revoke_grant(PERSON, AGENT).await, Ok(true));
    assert_eq!(refresh(&idp, &refresh_token).await.status, 400);
}

#[tokio::test]
async fn a_pair_with_nothing_to_remove_says_false_and_touches_no_other_pair() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let tokens = agent_tokens(&idp).await;
    let refresh_token = tokens["refresh_token"].as_str().unwrap().to_owned();
    assert_eq!(client.revoke_grant("someone_else", AGENT).await, Ok(false));
    assert_eq!(
        client.revoke_grant(PERSON, "another_client").await,
        Ok(false)
    );
    assert_eq!(refresh(&idp, &refresh_token).await.status, 200);
    assert_eq!(client.revoke_grant(PERSON, AGENT).await, Ok(true));
    assert_eq!(
        client.revoke_grant(PERSON, AGENT).await,
        Ok(false),
        "the second call finds nothing: false is not a failure"
    );
}

#[tokio::test]
async fn every_switch_of_the_fake_is_an_answer_the_client_names_and_none_confirms() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let tokens = agent_tokens(&idp).await;
    let refresh_token = tokens["refresh_token"].as_str().unwrap().to_owned();
    let cases = [
        (Fault::RevokeFalse, Ok(false)),
        (
            Fault::RevokeRefused,
            Err(revoke_error(RevokeProblem::Forbidden)),
        ),
        (Fault::Down, Err(OidcError::Unavailable(Cause::Unreachable))),
        (Fault::Empty500, Err(OidcError::Unavailable(Cause::Server))),
    ];
    for (fault, expected) in cases {
        idp.control().set(fault, true);
        assert_eq!(
            client.revoke_grant(PERSON, AGENT).await,
            expected,
            "{fault:?}"
        );
        idp.control().set(fault, false);
    }
    assert_eq!(
        refresh(&idp, &refresh_token).await.status,
        200,
        "no switch removed the refresh token"
    );
}

#[tokio::test]
async fn a_client_the_provider_does_not_know_or_does_not_allow_is_refused_not_an_outage() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let wrong = Settings::new(idp.issuer(), WEB, "not-the-secret", REDIRECT).unwrap();
    let error = client_with(wrong, &time).revoke_grant(PERSON, AGENT).await;
    assert_eq!(error, Err(revoke_error(RevokeProblem::Unauthorized)));
    assert_eq!(error.unwrap_err().refusal(), None, "not an outage");
    // The agent's own public client has no secret to prove who it is with, and is no client that may revoke.
    let unknown = Settings::new(idp.issuer(), "no_such_client", SECRET, REDIRECT).unwrap();
    let error = client_with(unknown, &time)
        .revoke_grant(PERSON, AGENT)
        .await;
    assert_eq!(error, Err(revoke_error(RevokeProblem::Unauthorized)));
}

#[tokio::test]
async fn a_subject_or_a_client_id_that_could_not_have_been_issued_makes_no_call() {
    let served = stub::Stub::start(|_| stub::json(200, r#"{"revoked":true}"#)).await;
    let time = Time::at(NOW);
    let client = client(&served.issuer, &time);
    let long_client = "c".repeat(256);
    let long_subject = "s".repeat(256);
    let bad: [(&str, &str); 9] = [
        ("", AGENT),
        (PERSON, ""),
        (PERSON, &long_client),
        (&long_subject, AGENT),
        ("a\u{0}b", AGENT),
        ("a\u{202e}b", AGENT),
        ("a\u{200b}b", AGENT),
        (PERSON, "has space"),
        (PERSON, "caf\u{e9}"),
    ];
    for (sub, client_id) in bad {
        assert_eq!(
            client.revoke_grant(sub, client_id).await,
            Err(revoke_error(RevokeProblem::InputInvalid)),
            "{sub:?} {client_id:?}"
        );
    }
    assert_eq!(served.count(), 0);
    // The longest ones that are allowed go through.
    let longest_client = "c".repeat(255);
    let longest_subject = "s".repeat(255);
    assert_eq!(
        client.revoke_grant(&longest_subject, &longest_client).await,
        Ok(true)
    );
    assert_eq!(served.count(), 1);
}

#[tokio::test]
async fn the_request_is_one_json_post_with_the_clients_basic_credential_and_exactly_two_members() {
    let served = stub::Stub::start(|_| stub::json(200, r#"{"revoked":false}"#)).await;
    let time = Time::at(NOW);
    let client = client(&served.issuer, &time);
    // A subject and a client id with characters that a JSON text must escape.
    let subject = "quote\"back\\slash{}";
    let client_id = "id,with\"quote";
    assert_eq!(client.revoke_grant(subject, client_id).await, Ok(false));
    let seen = served.requests();
    assert_eq!(seen.len(), 1, "one request");
    let request = &seen[0];
    assert_eq!(
        (request.method.as_str(), request.path.as_str()),
        ("POST", "/api/internal/oauth/grants/revoke")
    );
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert_eq!(request.header("accept-encoding"), Some("identity"));
    let credential = request.header("authorization").expect("a credential");
    assert!(credential.starts_with("Basic "));
    let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
    assert_eq!(body, json!({"user_sub": subject, "client_id": client_id}));
    assert_eq!(body.as_object().unwrap().len(), 2);
    assert!(
        !String::from_utf8_lossy(&request.body).contains(SECRET),
        "the secret is in the header and nowhere else"
    );
}

#[tokio::test]
async fn an_answer_that_is_not_true_or_false_is_no_answer() {
    let bodies = [
        r#"{}"#,
        r#"{"revoked":"true"}"#,
        r#"{"revoked":1}"#,
        r#"{"revoked":null}"#,
        r#"{"Revoked":true}"#,
    ];
    for body in bodies {
        let served = stub::Stub::start(move |_| stub::json(200, body)).await;
        let time = Time::at(NOW);
        let error = client(&served.issuer, &time)
            .revoke_grant(PERSON, AGENT)
            .await;
        assert_eq!(error, Err(revoke_error(RevokeProblem::NoAnswer)), "{body}");
    }
    let served =
        stub::Stub::start(|_| stub::json(200, r#"{"revoked":true,"revoked":false}"#)).await;
    let time = Time::at(NOW);
    assert_eq!(
        client(&served.issuer, &time)
            .revoke_grant(PERSON, AGENT)
            .await,
        Err(OidcError::Unavailable(Cause::NotJson)),
        "a member named twice is not an answer"
    );
    // Other members are ignored.
    let served =
        stub::Stub::start(|_| stub::json(200, r#"{"revoked":true,"note":"ignored"}"#)).await;
    assert_eq!(
        client(&served.issuer, &time)
            .revoke_grant(PERSON, AGENT)
            .await,
        Ok(true)
    );
}

#[tokio::test]
async fn a_reply_with_the_wrong_type_encoding_or_size_is_an_outage_and_the_request_is_not_repeated()
{
    let big = {
        let mut body = br#"{"revoked":true}"#.to_vec();
        body.resize(MAX_REPLY + 1, b' ');
        body
    };
    let exact = {
        let mut body = br#"{"revoked":true}"#.to_vec();
        body.resize(MAX_REPLY, b' ');
        body
    };
    type Reply = Box<dyn Fn() -> Answer + Send + Sync>;
    let cases: Vec<(Reply, Result<bool, OidcError>)> = vec![
        (
            Box::new(|| {
                stub::reply(
                    200,
                    &[("Content-Type", "text/html")],
                    br#"{"revoked":true}"#,
                )
            }),
            Err(OidcError::Unavailable(Cause::ContentType)),
        ),
        (
            Box::new(|| stub::reply(200, &[], br#"{"revoked":true}"#)),
            Err(OidcError::Unavailable(Cause::ContentType)),
        ),
        (
            Box::new(|| {
                stub::reply(
                    200,
                    &[
                        ("Content-Type", "application/json"),
                        ("Content-Encoding", "gzip"),
                    ],
                    br#"{"revoked":true}"#,
                )
            }),
            Err(OidcError::Unavailable(Cause::ContentEncoding)),
        ),
        (
            Box::new(|| stub::json(200, "not json")),
            Err(OidcError::Unavailable(Cause::NotJson)),
        ),
        (
            Box::new(move || stub::json(200, std::str::from_utf8(&big).unwrap())),
            Err(OidcError::Unavailable(Cause::TooLarge)),
        ),
        (
            Box::new(move || stub::json(200, std::str::from_utf8(&exact).unwrap())),
            Ok(true),
        ),
        (
            Box::new(|| Answer::Close),
            Err(OidcError::Unavailable(Cause::Unreachable)),
        ),
        (
            Box::new(|| Answer::Raw(b"garbage".to_vec())),
            Err(OidcError::Unavailable(Cause::Unreachable)),
        ),
    ];
    for (answer, expected) in cases {
        let served = stub::Stub::start(move |_| answer()).await;
        let time = Time::at(NOW);
        let got = client(&served.issuer, &time)
            .revoke_grant(PERSON, AGENT)
            .await;
        assert_eq!(got, expected);
        assert_eq!(served.count(), 1, "one request, never a second");
    }
}

#[tokio::test]
async fn a_provider_that_hangs_or_trickles_is_cut_off_at_the_limit() {
    let served = stub::Stub::start(|_| Answer::Hang).await;
    let time = Time::at(NOW);
    let settings = settings_for(&served.issuer)
        .timeout(Duration::from_millis(400))
        .unwrap();
    let started = std::time::Instant::now();
    let got = client_with(settings, &time)
        .revoke_grant(PERSON, AGENT)
        .await;
    assert_eq!(got, Err(OidcError::Unavailable(Cause::Timeout)));
    assert!(started.elapsed() < Duration::from_millis(2000));
    assert_eq!(served.count(), 1);

    let body = r#"{"revoked":true}"#;
    let head = format!(
        "HTTP/1.1 200 X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let served = stub::Stub::start(move |_| Answer::BodyTrickle {
        head: head.clone().into_bytes(),
        body: body.as_bytes().to_vec(),
        pause: Duration::from_millis(40),
    })
    .await;
    let settings = settings_for(&served.issuer)
        .timeout(Duration::from_millis(300))
        .unwrap();
    assert_eq!(
        client_with(settings, &time)
            .revoke_grant(PERSON, AGENT)
            .await,
        Err(OidcError::Unavailable(Cause::Timeout))
    );
}

#[tokio::test]
async fn a_redirect_takes_the_secret_nowhere() {
    let elsewhere = stub::Stub::start(|_| stub::json(200, r#"{"revoked":true}"#)).await;
    let location = elsewhere.url("/collect");
    let served =
        stub::Stub::start(move |_| stub::reply(307, &[("Location", &location)], b"")).await;
    let time = Time::at(NOW);
    let got = client(&served.issuer, &time)
        .revoke_grant(PERSON, AGENT)
        .await;
    assert_eq!(got, Err(OidcError::Unavailable(Cause::Redirect)));
    assert_eq!(served.count(), 1);
    assert_eq!(
        elsewhere.count(),
        0,
        "a 307 would send the same POST, secret and all"
    );
}

#[tokio::test]
async fn statuses_are_told_apart_by_what_the_caller_can_do() {
    let cases: [(u16, &str, Result<bool, OidcError>); 11] = [
        (
            401,
            r#"{"error":"invalid_client"}"#,
            Err(revoke_error(RevokeProblem::Unauthorized)),
        ),
        (401, "", Err(revoke_error(RevokeProblem::Unauthorized))),
        (
            403,
            r#"{"error":"access_denied"}"#,
            Err(revoke_error(RevokeProblem::Forbidden)),
        ),
        (
            403,
            "<html>no</html>",
            Err(revoke_error(RevokeProblem::Forbidden)),
        ),
        (
            400,
            r#"{"error":"invalid_request"}"#,
            Err(revoke_error(RevokeProblem::Refused)),
        ),
        (413, "", Err(revoke_error(RevokeProblem::Refused))),
        (
            415,
            r#"{"error":"invalid_request"}"#,
            Err(revoke_error(RevokeProblem::Refused)),
        ),
        (
            429,
            r#"{"error":"slow_down"}"#,
            Err(OidcError::Unavailable(Cause::Server)),
        ),
        (
            400,
            r#"{"error":"temporarily_unavailable"}"#,
            Err(OidcError::Unavailable(Cause::Server)),
        ),
        (503, "", Err(OidcError::Unavailable(Cause::Server))),
        (204, "", Err(OidcError::Unavailable(Cause::Status))),
    ];
    for (status, body, expected) in cases {
        let served = stub::Stub::start(move |_| {
            stub::reply(
                status,
                &[("Content-Type", "application/json")],
                body.as_bytes(),
            )
        })
        .await;
        let time = Time::at(NOW);
        let got = client(&served.issuer, &time)
            .revoke_grant(PERSON, AGENT)
            .await;
        assert_eq!(got, expected, "{status} {body}");
    }
}

#[tokio::test]
async fn nothing_the_provider_says_or_the_call_holds_is_printed() {
    // The words a hostile provider could put in an answer, and the secret, a subject and a client id of the call.
    let served = stub::Stub::start(|_| {
        stub::reply(
            403,
            &[("Content-Type", "application/json")],
            br#"{"error":"PROVIDER-WORD","error_description":"PROVIDER-TEXT","revoked":true}"#,
        )
    })
    .await;
    let time = Time::at(NOW);
    let client = client(&served.issuer, &time);
    let error = client
        .revoke_grant("subject-0123456789", "client-0123456789")
        .await
        .unwrap_err();
    let shown = format!("{error} {error:?} {client:?}");
    for word in [
        "PROVIDER",
        SECRET,
        "subject-0123456789",
        "client-0123456789",
    ] {
        assert!(!shown.contains(word), "{word} in {shown}");
    }
    assert_eq!(error.code(), "revoke_forbidden");
    assert_eq!(error.refusal(), None);
}

#[tokio::test]
async fn the_revoke_goes_to_the_origin_of_the_issuer_and_not_under_its_path() {
    let served = stub::Stub::start(|_| stub::json(200, r#"{"revoked":true}"#)).await;
    let time = Time::at(NOW);
    // Gatehouse's issuer carries a path (`/api/auth`); its internal routes are at the root of the host.
    for path in ["/api/auth", "/api/auth/", "/some/other/path"] {
        let issuer = format!("{}{path}", served.issuer);
        assert_eq!(
            client(&issuer, &time).revoke_grant(PERSON, AGENT).await,
            Ok(true),
            "{path}"
        );
    }
    let seen = served.requests();
    assert_eq!(seen.len(), 3);
    for request in &seen {
        assert_eq!(
            (request.method.as_str(), request.path.as_str()),
            ("POST", "/api/internal/oauth/grants/revoke")
        );
    }
}

#[tokio::test]
async fn the_answers_of_the_real_route_are_the_ones_the_client_names() {
    let time = Time::at(NOW);
    let cases = [
        (
            401,
            r#"{"error":"invalid_client"}"#,
            Err(revoke_error(RevokeProblem::Unauthorized)),
        ),
        (
            403,
            r#"{"error":"forbidden"}"#,
            Err(revoke_error(RevokeProblem::Forbidden)),
        ),
        (
            400,
            r#"{"error":"invalid_request","detail":"user_sub"}"#,
            Err(revoke_error(RevokeProblem::Refused)),
        ),
        (200, r#"{"revoked":true}"#, Ok(true)),
        (200, r#"{"revoked":false}"#, Ok(false)),
    ];
    for (status, body, expected) in cases {
        let served = stub::Stub::start(move |_| stub::json(status, body)).await;
        assert_eq!(
            client(&served.issuer, &time)
                .revoke_grant(PERSON, AGENT)
                .await,
            expected,
            "{status} {body}"
        );
    }
}
