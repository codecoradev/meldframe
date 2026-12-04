//! The limits of every call to the provider (ADR-0022, Bounds on every input), asked through the discovery fetch with a
//! stub that answers what a test scripts: size to the byte, time, redirects, content type and encoding, status.

mod common;

use common::stub::{self, Answer, Stub};
use common::*;
use meldframe_http_oidc::{Cause, DocumentProblem, MAX_REPLY, OidcClient, OidcError, Settings};
use std::time::{Duration, Instant};

const JSON: (&str, &str) = ("Content-Type", "application/json");

fn quick(issuer: &str, time: &Time, millis: u64) -> OidcClient {
    let settings = Settings::new(issuer, WEB, SECRET, REDIRECT)
        .unwrap()
        .timeout(Duration::from_millis(millis))
        .unwrap();
    client_with(settings, time)
}

/// The error of a discovery fetch whose reply is `answer`. A document that gets through the HTTP rules is one with no
/// member in it, so the answer for a reply that passes is `Document(DiscoveryMalformed)`.
async fn asked(answer: impl Fn() -> Answer + Send + Sync + 'static) -> OidcError {
    let stub = Stub::start(move |_| answer()).await;
    let time = Time::at(NOW);
    err(quick(&stub.issuer, &time, 1500).discovery().await)
}

const PASSED: OidcError = OidcError::Document(DocumentProblem::DiscoveryMalformed);

#[tokio::test]
async fn a_reply_of_exactly_the_limit_is_read_and_one_byte_more_is_refused() {
    assert_eq!(MAX_REPLY, 64 * 1024);
    for (len, want) in [
        (MAX_REPLY - 1, PASSED),
        (MAX_REPLY, PASSED),
        (MAX_REPLY + 1, OidcError::Unavailable(Cause::TooLarge)),
        (MAX_REPLY * 4, OidcError::Unavailable(Cause::TooLarge)),
    ] {
        let body = stub::json_of_len(len);
        let got = asked(move || stub::reply(200, &[JSON], body.as_bytes())).await;
        assert_eq!(got, want, "announced length {len}");
    }
}

#[tokio::test]
async fn a_chunked_reply_has_the_same_limit_by_what_arrives() {
    let at_limit = stub::json_of_len(MAX_REPLY);
    let over = stub::json_of_len(MAX_REPLY + 1);
    for (body, want) in [
        (at_limit, PASSED),
        (over, OidcError::Unavailable(Cause::TooLarge)),
    ] {
        let got = asked(move || {
            let bytes = body.as_bytes();
            let (a, rest) = bytes.split_at(1000);
            let (b, c) = rest.split_at(rest.len() / 2);
            stub::chunked(200, &[JSON], &[a, b, c])
        })
        .await;
        assert_eq!(got, want);
    }
    // Many small chunks that add up to more than the limit.
    let got = asked(|| {
        let chunk = [b' '; 100];
        let chunks: Vec<&[u8]> = (0..2000).map(|_| &chunk[..]).collect();
        stub::chunked(200, &[JSON], &chunks)
    })
    .await;
    assert_eq!(got, OidcError::Unavailable(Cause::TooLarge));
}

#[tokio::test]
async fn a_length_that_is_announced_over_the_limit_is_refused_before_the_body_is_read() {
    let started = Instant::now();
    let got = asked(|| {
        Answer::Raw(
            b"HTTP/1.1 200 X\r\nContent-Type: application/json\r\nContent-Length: 99999999999\r\nConnection: close\r\n\r\n{"
                .to_vec(),
        )
    })
    .await;
    assert_eq!(got, OidcError::Unavailable(Cause::TooLarge));
    assert!(
        started.elapsed() < Duration::from_millis(1200),
        "refused on the header, not at the time limit"
    );
}

#[tokio::test]
async fn a_reply_that_stops_short_of_its_announced_length_is_unreachable() {
    let got = asked(|| {
        Answer::Raw(b"HTTP/1.1 200 X\r\nContent-Type: application/json\r\nContent-Length: 500\r\n\r\n{\"a\":".to_vec())
    })
    .await;
    assert_eq!(got, OidcError::Unavailable(Cause::Unreachable));
}

#[tokio::test]
async fn a_redirect_is_never_followed() {
    for status in [301u16, 302, 303, 307, 308] {
        // The place it points at, which must never be asked.
        let target = Stub::start(|_| stub::json(200, "{}")).await;
        let location = target.url("/.well-known/openid-configuration");
        let source =
            Stub::start(move |_| stub::reply(status, &[("Location", &location), JSON], b"{}"))
                .await;
        let time = Time::at(NOW);
        let error = err(quick(&source.issuer, &time, 1500).discovery().await);
        assert_eq!(error, OidcError::Unavailable(Cause::Redirect), "{status}");
        assert_eq!(source.count(), 1, "{status}");
        assert_eq!(
            target.count(),
            0,
            "{status}: the address in Location was asked"
        );
    }
}

#[tokio::test]
async fn a_redirect_with_no_location_or_a_loop_is_still_just_a_redirect() {
    let error = asked(|| stub::reply(302, &[], b"")).await;
    assert_eq!(error, OidcError::Unavailable(Cause::Redirect));
    let stub = Stub::start_with(|base| {
        let base = base.to_owned();
        Box::new(move |_| {
            stub::reply(
                302,
                &[(
                    "Location",
                    &format!("{base}/.well-known/openid-configuration"),
                )],
                b"",
            )
        })
    })
    .await;
    let time = Time::at(NOW);
    let error = err(quick(&stub.issuer, &time, 1500).discovery().await);
    assert_eq!(error, OidcError::Unavailable(Cause::Redirect));
    assert_eq!(stub.count(), 1);
}

#[tokio::test]
async fn the_content_type_must_be_json_given_once_with_no_parameter_but_utf_8() {
    let body = b"{}";
    for good in [
        "application/json",
        "Application/JSON",
        "application/json; charset=utf-8",
        "application/json;charset=UTF-8",
        "application/json ; charset=utf-8 ",
    ] {
        let got = asked(move || stub::reply(200, &[("Content-Type", good)], body)).await;
        assert_eq!(got, PASSED, "{good}");
    }
    for bad in [
        "text/html",
        "text/plain",
        "application/jsonx",
        "application/xjson",
        "application/json-seq",
        "application/jwk-set+json",
        "application/json; charset=latin-1",
        "application/json; charset=utf-16",
        "application/json; boundary=x",
        "application/json; charset=utf-8; x=1",
        "application/json, text/html",
        "text/html, application/json",
        "application/javascript",
        "image/png",
        "",
        "json",
    ] {
        let got = asked(move || stub::reply(200, &[("Content-Type", bad)], body)).await;
        assert_eq!(got, OidcError::Unavailable(Cause::ContentType), "{bad:?}");
    }
    // No header at all.
    let got = asked(|| stub::reply(200, &[], body)).await;
    assert_eq!(got, OidcError::Unavailable(Cause::ContentType));
    // The header given twice, even when both are good.
    let got = asked(|| stub::reply(200, &[JSON, JSON], body)).await;
    assert_eq!(got, OidcError::Unavailable(Cause::ContentType));
    let got = asked(|| stub::reply(200, &[JSON, ("Content-Type", "text/html")], body)).await;
    assert_eq!(got, OidcError::Unavailable(Cause::ContentType));
}

#[tokio::test]
async fn an_encoded_reply_is_refused_and_identity_is_not() {
    for encoding in ["gzip", "br", "deflate", "zstd", "identity, gzip", "x"] {
        let got =
            asked(move || stub::reply(200, &[JSON, ("Content-Encoding", encoding)], b"{}")).await;
        assert_eq!(
            got,
            OidcError::Unavailable(Cause::ContentEncoding),
            "{encoding}"
        );
    }
    let got = asked(|| stub::reply(200, &[JSON, ("Content-Encoding", "identity")], b"{}")).await;
    assert_eq!(got, PASSED);
    // A gzip body that would inflate to more than the limit must not be inflated at all.
    let got = asked(|| {
        stub::reply(
            200,
            &[JSON, ("Content-Encoding", "gzip")],
            &[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3],
        )
    })
    .await;
    assert_eq!(got, OidcError::Unavailable(Cause::ContentEncoding));
}

#[tokio::test]
async fn a_status_other_than_200_is_an_outage_whatever_the_body_says() {
    let document = serde_json::to_string(&discovery_doc("http://127.0.0.1:1")).unwrap();
    for status in [500u16, 501, 502, 503, 504, 599] {
        let body = document.clone();
        let got = asked(move || stub::json(status, &body)).await;
        assert_eq!(got, OidcError::Unavailable(Cause::Server), "{status}");
    }
    for status in [201u16, 202, 206, 400, 401, 403, 404, 408, 410, 429, 499] {
        let body = document.clone();
        let got = asked(move || stub::json(status, &body)).await;
        assert_eq!(got, OidcError::Unavailable(Cause::Status), "{status}");
    }
}

#[tokio::test]
async fn every_outage_is_a_503_and_never_a_401() {
    for cause in [
        Cause::Unreachable,
        Cause::Timeout,
        Cause::Server,
        Cause::Status,
        Cause::Redirect,
        Cause::TooLarge,
        Cause::ContentType,
        Cause::ContentEncoding,
        Cause::NotJson,
        Cause::Backoff,
    ] {
        let error = OidcError::Unavailable(cause);
        assert_eq!(error.refusal(), Some("unavailable"), "{cause:?}");
        assert_eq!(error.login_error(), "unavailable");
        assert!(error.is_outage());
        assert!(error.code().starts_with("provider_"), "{}", error.code());
    }
}

#[tokio::test]
async fn a_provider_that_says_nothing_is_cut_off_at_the_time_limit() {
    let stub = Stub::start(|_| Answer::Hang).await;
    let time = Time::at(NOW);
    let client = quick(&stub.issuer, &time, 300);
    let started = Instant::now();
    let error = err(client.discovery().await);
    let took = started.elapsed();
    assert_eq!(error, OidcError::Unavailable(Cause::Timeout));
    assert!(took >= Duration::from_millis(280), "{took:?}");
    assert!(took < Duration::from_millis(1500), "{took:?}");
}

#[tokio::test]
async fn a_provider_that_answers_a_byte_at_a_time_is_cut_off_as_one_that_does_not_answer() {
    // The reply is a good one and would be read in full, but at ten milliseconds a byte it takes seconds. The head
    // comes at once, so every read makes progress inside the limit and only a limit on the whole exchange stops it.
    let doc = serde_json::to_string(&discovery_doc("http://127.0.0.1:1")).unwrap();
    let stub = Stub::start(move |_| {
        let head = format!(
            "HTTP/1.1 200 X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            doc.len()
        );
        Answer::BodyTrickle {
            head: head.into_bytes(),
            body: doc.clone().into_bytes(),
            pause: Duration::from_millis(10),
        }
    })
    .await;
    let time = Time::at(NOW);
    let client = quick(&stub.issuer, &time, 400);
    let started = Instant::now();
    let error = err(client.discovery().await);
    assert_eq!(error, OidcError::Unavailable(Cause::Timeout));
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn a_slow_head_is_cut_off_too() {
    let stub = Stub::start(|_| {
        Answer::Trickle(
            b"HTTP/1.1 200 X\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}"
                .to_vec(),
            Duration::from_millis(20),
        )
    })
    .await;
    let time = Time::at(NOW);
    let error = err(quick(&stub.issuer, &time, 300).discovery().await);
    assert_eq!(error, OidcError::Unavailable(Cause::Timeout));
}

#[tokio::test]
async fn a_closed_connection_a_refused_port_and_garbage_are_unreachable() {
    let stub = Stub::start(|_| Answer::Close).await;
    let time = Time::at(NOW);
    let error = err(quick(&stub.issuer, &time, 1500).discovery().await);
    assert_eq!(error, OidcError::Unavailable(Cause::Unreachable));

    let garbage = asked(|| Answer::Raw(b"this is not http at all\r\n\r\n".to_vec())).await;
    assert_eq!(garbage, OidcError::Unavailable(Cause::Unreachable));

    // A port nothing listens on: bind, note the address, drop.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let error = err(quick(&issuer, &time, 1500).discovery().await);
    assert_eq!(error, OidcError::Unavailable(Cause::Unreachable));
}

#[tokio::test]
async fn the_time_limit_is_the_longest_of_the_settings_and_at_most_five_seconds() {
    let ok = Settings::new("http://127.0.0.1:1", WEB, SECRET, REDIRECT).unwrap();
    assert!(ok.clone().timeout(Duration::from_millis(1)).is_ok());
    assert!(ok.clone().timeout(Duration::from_secs(5)).is_ok());
    for bad in [
        Duration::ZERO,
        Duration::from_millis(5001),
        Duration::from_secs(60),
    ] {
        assert_eq!(
            ok.clone().timeout(bad).unwrap_err(),
            meldframe_http_oidc::SettingsError::Timeout,
            "{bad:?}"
        );
    }
}

#[tokio::test]
async fn a_failed_fetch_leaves_nothing_cached_and_is_not_asked_again_inside_five_seconds() {
    let stub = Stub::start(|_| stub::reply(503, &[], b"")).await;
    let time = Time::at(NOW);
    let client = quick(&stub.issuer, &time, 1500);
    assert_eq!(
        err(client.discovery().await),
        OidcError::Unavailable(Cause::Server)
    );
    assert_eq!(stub.count(), 1);
    // Inside five seconds nothing is sent, and the refusal is an outage that names the backoff.
    time.advance(4);
    assert_eq!(
        err(client.discovery().await),
        OidcError::Unavailable(Cause::Backoff)
    );
    assert_eq!(stub.count(), 1);
    // At five seconds the next attempt is made.
    time.advance(1);
    assert_eq!(
        err(client.discovery().await),
        OidcError::Unavailable(Cause::Server)
    );
    assert_eq!(stub.count(), 2);
}

#[tokio::test]
async fn the_request_has_no_credentials_and_names_the_client() {
    let stub = Stub::start(|_| stub::json(200, "{}")).await;
    let time = Time::at(NOW);
    let _ = quick(&stub.issuer, &time, 1500).discovery().await;
    let req = &stub.requests()[0];
    assert_eq!(req.header("user-agent"), Some("meldframe-oidc-client"));
    assert!(req.header("host").is_some_and(|h| stub.issuer.ends_with(h)));
    assert!(req.header("authorization").is_none());
}
