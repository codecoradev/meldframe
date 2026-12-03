//! Each switch of the fake, and the consumer that must refuse what it writes. The consumer is `meldframe-oidc`: the
//! key set parsed by `Jwks::parse`, the access token by `verify_access_token`, the ID token by `verify_id_token` and
//! the authorization response by `Attempt::finish`. Every case first shows the token good with the switch off, so that
//! the refusal is the switch's and nothing else's.

mod common;

use common::*;
use meldframe_fake_idp::{ClientError, FakeIdp, Fault, Key, request};
use meldframe_oidc::{AccessError, IdTokenError, Jwks, Returned, TierMode, VerifyError as V};
use std::time::{Duration, Instant};

const SCOPE: [&str; 2] = ["openid", "offline_access"];

fn access(idp: &FakeIdp) -> String {
    idp.control()
        .access_token(AGENT, "gh_person_1", &SCOPE, RESOURCE)
}

fn refused_access(idp: &FakeIdp, keys: &Jwks, token: &str) -> AccessError {
    check_access(idp, keys, token, NOW, TierMode::Off).expect_err("the token must be refused")
}

/// The switch alone makes the access token and the ID token of the fake refused, and with it off both are good.
async fn refused_by(fault: Fault, access_refusal: V, id_refusal: V) {
    let idp = start().await;
    let keys = jwks(&idp).await;
    let attempt = attempt();
    let (state, nonce) = (attempt.state().to_owned(), attempt.nonce().to_owned());
    let redeemed = attempt
        .finish(
            Returned {
                state: &state,
                iss: None,
            },
            idp.issuer(),
            NOW,
        )
        .unwrap();
    let id = || idp.control().id_token(WEB, "gh_person_1", Some(&nonce));
    assert!(check_access(&idp, &keys, &access(&idp), NOW, TierMode::Off).is_ok());
    assert!(check_id(&idp, &keys, &id(), &redeemed, NOW).is_ok());
    idp.control().set(fault, true);
    let refused = refused_access(&idp, &keys, &access(&idp));
    assert_eq!(
        refused,
        AccessError::Token(access_refusal),
        "{fault:?} on the access token"
    );
    let refused = check_id(&idp, &keys, &id(), &redeemed, NOW).unwrap_err();
    assert_eq!(
        refused,
        IdTokenError::Token(id_refusal),
        "{fault:?} on the ID token"
    );
    idp.control().set(fault, false);
    assert!(check_access(&idp, &keys, &access(&idp), NOW, TierMode::Off).is_ok());
}

#[tokio::test]
async fn a_wrong_issuer_is_refused() {
    refused_by(Fault::WrongIssuer, V::BadIssuer, V::BadIssuer).await;
}

#[tokio::test]
async fn a_wrong_audience_is_refused() {
    refused_by(Fault::WrongAudience, V::BadAudience, V::BadAudience).await;
}

#[tokio::test]
async fn an_expired_token_is_refused() {
    refused_by(Fault::Expired, V::Expired, V::Expired).await;
}

#[tokio::test]
async fn a_bad_signature_is_refused() {
    refused_by(Fault::BadSignature, V::BadSignature, V::BadSignature).await;
}

#[tokio::test]
async fn a_token_of_the_wrong_type_is_refused() {
    // A logout token's `typ` on an access token or an ID token: not a thing either of them may say.
    refused_by(Fault::WrongType, V::BadTyp, V::BadTyp).await;
}

#[tokio::test]
async fn a_clock_that_is_off_is_refused_beyond_the_leeway_and_not_within_it() {
    let idp = start().await;
    let keys = jwks(&idp).await;
    let control = idp.control();
    control.skew(30);
    assert!(
        check_access(&idp, &keys, &access(&idp), NOW, TierMode::Off).is_ok(),
        "30 s ahead is within the leeway"
    );
    control.skew(-30);
    assert!(
        check_access(&idp, &keys, &access(&idp), NOW, TierMode::Off).is_ok(),
        "30 s behind is within the leeway"
    );
    control.skew(3600);
    assert_eq!(
        refused_access(&idp, &keys, &access(&idp)),
        AccessError::Token(V::IssuedInFuture)
    );
    control.skew(-7200);
    assert_eq!(
        refused_access(&idp, &keys, &access(&idp)),
        AccessError::Token(V::Expired)
    );
}

#[tokio::test]
async fn a_rotation_is_seen_by_a_consumer_that_fetches_the_key_set_again() {
    let idp = start().await;
    let control = idp.control();
    let old = access(&idp);
    let stale = jwks(&idp).await;
    assert_eq!(
        check_access(&idp, &stale, &old, NOW, TierMode::Off)
            .unwrap()
            .kid(),
        "fake-key-a"
    );
    // Announced: both keys published, A still signs. The consumer's old set still verifies what A signs.
    control.publish(&[Key::A, Key::B]);
    assert!(check_access(&idp, &stale, &access(&idp), NOW, TierMode::Off).is_ok());
    // Rotated: B signs. A consumer with the old set does not know the key; this is the one refusal that says "fetch again".
    control.sign_with(Key::B);
    let fresh_token = access(&idp);
    assert_eq!(
        refused_access(&idp, &stale, &fresh_token),
        AccessError::Token(V::UnknownKid)
    );
    let both = jwks(&idp).await;
    assert_eq!(both.usable(), 2);
    assert_eq!(
        check_access(&idp, &both, &fresh_token, NOW, TierMode::Off)
            .unwrap()
            .kid(),
        "fake-key-b"
    );
    assert!(
        check_access(&idp, &both, &old, NOW, TierMode::Off).is_ok(),
        "the overlap: a token A signed is still good"
    );
    // Retired: only B is published. A token A signed earlier is refused from then on.
    control.publish(&[Key::B]);
    let only_b = jwks(&idp).await;
    assert_eq!(only_b.len(), 1);
    assert_eq!(
        refused_access(&idp, &only_b, &old),
        AccessError::Token(V::UnknownKid)
    );
    assert!(check_access(&idp, &only_b, &fresh_token, NOW, TierMode::Off).is_ok());
}

#[tokio::test]
async fn a_key_that_is_not_published_signs_tokens_no_refetch_can_verify() {
    let idp = start().await;
    idp.control().sign_with(Key::B);
    let keys = jwks(&idp).await;
    assert_eq!(
        refused_access(&idp, &keys, &access(&idp)),
        AccessError::Token(V::UnknownKid)
    );
}

#[tokio::test]
async fn a_provider_that_is_down_answers_nothing_and_comes_back() {
    let idp = start().await;
    let control = idp.control();
    control.set(Fault::Down, true);
    let wait = Duration::from_secs(2);
    for path in [
        "/.well-known/openid-configuration",
        "/jwks.json",
        "/authorize",
        "/token",
    ] {
        let outcome = request("GET", &idp.url(path), &[], b"", wait).await;
        assert!(
            matches!(outcome, Err(ClientError::Io)),
            "{path}: {outcome:?}"
        );
    }
    control.set(Fault::Down, false);
    assert_eq!(get(&idp, "/jwks.json").await.status, 200);
}

#[tokio::test]
async fn a_slow_provider_answers_after_a_consumer_with_a_time_limit_has_gone() {
    let idp = start().await;
    idp.control().slow(Duration::from_millis(600));
    let url = idp.url("/jwks.json");
    let outcome = request("GET", &url, &[], b"", Duration::from_millis(150)).await;
    assert_eq!(outcome.unwrap_err(), ClientError::Timeout);
    // A consumer that waits is answered, late.
    let started = Instant::now();
    let reply = request("GET", &url, &[], b"", Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(reply.status, 200);
    assert!(started.elapsed() >= Duration::from_millis(600));
}

#[tokio::test]
async fn an_empty_500_gives_a_consumer_no_key_set_and_no_tokens() {
    let idp = start().await;
    idp.control().set(Fault::Empty500, true);
    for path in [
        "/.well-known/openid-configuration",
        "/jwks.json",
        "/authorize",
        "/token",
    ] {
        let reply = get(&idp, path).await;
        assert_eq!((reply.status, reply.body.len()), (500, 0), "{path}");
    }
    // What a consumer makes of that body: no key set, so nothing to verify with.
    assert!(Jwks::parse(&get(&idp, "/jwks.json").await.body).is_err());
}

/// One request on a connection that stays open, and its whole answer (the head and `Content-Length` bytes).
async fn kept_alive_get(stream: &mut tokio::net::TcpStream) -> std::io::Result<Vec<u8>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    stream
        .write_all(b"GET /jwks.json HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .await?;
    let mut seen = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        seen.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&seen).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .to_ascii_lowercase()
                .split("content-length:")
                .nth(1)
                .and_then(|rest| rest.split("\r\n").next()?.trim().parse::<usize>().ok())
                .expect("a Content-Length");
            if body.len() >= length {
                return Ok(seen);
            }
        }
    }
}

#[tokio::test]
async fn down_ends_a_connection_that_is_already_open_and_not_only_new_ones() {
    let idp = start().await;
    let mut open = tokio::net::TcpStream::connect(idp.addr()).await.unwrap();
    let first = kept_alive_get(&mut open)
        .await
        .expect("a reply while it is up");
    assert!(first.starts_with(b"HTTP/1.1 200"));
    let again = kept_alive_get(&mut open)
        .await
        .expect("the connection is kept alive");
    assert!(again.starts_with(b"HTTP/1.1 200"));
    idp.control().set(Fault::Down, true);
    let outcome = tokio::time::timeout(Duration::from_secs(5), kept_alive_get(&mut open))
        .await
        .expect("it answered or closed, it did not hang");
    assert!(
        outcome.is_err(),
        "a request on the open connection got an answer while Down was on"
    );
    idp.control().set(Fault::Down, false);
    let mut fresh = tokio::net::TcpStream::connect(idp.addr()).await.unwrap();
    assert!(
        kept_alive_get(&mut fresh)
            .await
            .unwrap()
            .starts_with(b"HTTP/1.1 200")
    );
}
