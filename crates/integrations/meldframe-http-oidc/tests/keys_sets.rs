//! What a key set document may be: its format and size, the rules a bad one breaks, the `jwks_uri` it comes from, and
//! the hint that reads a kid from a token without verifying it.

mod common;

use common::stub;
use common::*;
use meldframe_fake_idp::Key;
use meldframe_http_oidc::{
    Cause, DocumentProblem, FRESH_SECS, MAX_REPLY, OidcError, REFETCH_SECS, STALE_SECS, Settings,
    kid_hint,
};
use meldframe_oidc::Lookup;
use serde_json::json;

#[tokio::test]
async fn a_clock_that_steps_back_does_not_keep_a_set_fresh() {
    let (served, client, time) = with(&[Key::A]).await;
    client.keys(None).await.unwrap();
    // The clock jumps back by two hours: the set is as far from now as it was, so it is not fresh.
    time.set(NOW - 2 * FRESH_SECS);
    client.keys(None).await.unwrap();
    assert_eq!(served.key_requests(), 2);
    // And a set a day and an hour away on either side is too old to serve stale.
    served.answer_keys(|| stub::reply(503, &[], b""));
    time.set(NOW - 2 * FRESH_SECS + STALE_SECS + 1);
    assert_eq!(err(client.keys(None).await), outage(Cause::Server));
}

#[tokio::test]
async fn the_key_set_may_be_served_as_a_jwk_set_and_as_nothing_else_than_json() {
    for (content_type, ok) in [
        ("application/json", true),
        ("application/jwk-set+json", true),
        ("application/jwk-set+json; charset=utf-8", true),
        ("Application/JWK-Set+JSON", true),
        ("text/plain", false),
        ("text/html", false),
        ("application/octet-stream", false),
        ("application/jwk+json", false),
        ("application/json; charset=latin-1", false),
        ("", false),
    ] {
        let (served, client, _) = with(&[Key::A]).await;
        let body = Served::set_of(&[Key::A]);
        served.answer_keys(move || stub::reply(200, &[("Content-Type", content_type)], &body));
        let got = client.keys(None).await;
        match (ok, got) {
            (true, Ok(_)) => {}
            (false, Err(e)) => assert_eq!(e, outage(Cause::ContentType), "{content_type:?}"),
            (ok, got) => panic!("{content_type:?}: wanted ok={ok}, got {got:?}"),
        }
    }
    let (served, client, _) = with(&[Key::A]).await;
    served.answer_keys(|| stub::reply(200, &[], &Served::set_of(&[Key::A])));
    assert_eq!(err(client.keys(None).await), outage(Cause::ContentType));
}

#[tokio::test]
async fn a_key_set_of_exactly_the_limit_is_read_and_one_byte_more_is_not() {
    let body = Served::set_of(&[Key::A]);
    for (len, ok) in [(MAX_REPLY, true), (MAX_REPLY + 1, false)] {
        let (served, client, _) = with(&[Key::A]).await;
        let mut padded = body.clone();
        padded.resize(len, b' ');
        served.serve_keys(padded);
        match client.keys(None).await {
            Ok(set) => assert!(ok && found(&set, A)),
            Err(e) => assert!(!ok && e == outage(Cause::TooLarge), "{e:?}"),
        }
    }
}

#[tokio::test]
async fn a_key_set_that_breaks_a_rule_is_refused_by_name_and_replaces_nothing() {
    let key = Key::A.jwk();
    let unusable = |kid: &str| json!({"kty": "EC", "kid": kid});
    let many: Vec<_> = (0..17).map(|i| unusable(&format!("k{i}"))).collect();
    let sixteen: Vec<_> = (0..16).map(|i| unusable(&format!("k{i}"))).collect();
    let cases = vec![
        (
            "not an object",
            "[]".to_owned(),
            DocumentProblem::KeySet(meldframe_oidc::JwksError::Malformed),
        ),
        (
            "keys is not an array",
            r#"{"keys":"x"}"#.to_owned(),
            DocumentProblem::KeySet(meldframe_oidc::JwksError::Malformed),
        ),
        (
            "an entry is not an object",
            r#"{"keys":[1]}"#.to_owned(),
            DocumentProblem::KeySet(meldframe_oidc::JwksError::Malformed),
        ),
        (
            "no keys member",
            "{}".to_owned(),
            DocumentProblem::KeySet(meldframe_oidc::JwksError::Malformed),
        ),
        (
            "17 keys",
            json!({"keys": many}).to_string(),
            DocumentProblem::KeySet(meldframe_oidc::JwksError::TooManyKeys),
        ),
        (
            "the same kid twice",
            json!({"keys": [key.clone(), key.clone()]}).to_string(),
            DocumentProblem::KeySet(meldframe_oidc::JwksError::DuplicateKid),
        ),
        (
            "no keys",
            r#"{"keys":[]}"#.to_owned(),
            DocumentProblem::KeySetEmpty,
        ),
        (
            "16 keys and none usable",
            json!({"keys": sixteen}).to_string(),
            DocumentProblem::KeySetEmpty,
        ),
        (
            "a key with no kid",
            json!({"keys": [{"kty": "RSA"}]}).to_string(),
            DocumentProblem::KeySetEmpty,
        ),
    ];
    for (name, body, want) in cases {
        let (served, client, _) = with(&[Key::A]).await;
        served.serve_keys(body.into_bytes());
        let error = err(client.keys(None).await);
        assert_eq!(error, OidcError::Document(want), "{name}");
        assert_eq!(error.refusal(), Some("unavailable"), "{name}");
        assert_eq!(error.login_error(), "unavailable", "{name}");
    }
}

#[tokio::test]
async fn a_set_with_one_usable_key_among_unusable_ones_is_kept() {
    let (served, client, _) = with(&[Key::A]).await;
    served.serve_keys(json!({"keys": [{"kty": "EC", "kid": "ec"}, Key::A.jwk(), {"kty": "oct", "kid": "hmac", "k": "AAAA"}]}).to_string().into_bytes());
    let set = client.keys(None).await.unwrap();
    assert!(found(&set, A));
    assert!(matches!(set.get("hmac"), Lookup::Refused));
}

#[tokio::test]
async fn the_key_set_follows_the_jwks_uri_of_the_document_and_nothing_else() {
    // The discovery document sends the keys to another path of the same origin.
    let served = Served::start(&[Key::A]).await;
    let time = Time::at(NOW);
    let other = stub::Stub::start_with(|base| {
        let base = base.to_owned();
        Box::new(move |req| match req.path.as_str() {
            "/.well-known/openid-configuration" => {
                let mut doc = discovery_doc(&base);
                doc["jwks_uri"] = json!(format!("{base}/keys/current"));
                stub::json(200, &doc.to_string())
            }
            "/keys/current" => {
                stub::json(200, &String::from_utf8(Served::set_of(&[Key::B])).unwrap())
            }
            _ => stub::reply(404, &[], b""),
        })
    })
    .await;
    let set = client(&other.issuer, &time).keys(None).await.unwrap();
    assert!(found(&set, B));
    assert_eq!(other.count_of("/keys/current"), 1);
    assert_eq!(served.key_requests(), 0);
}

#[tokio::test]
async fn the_fake_keys_are_read_from_the_fake() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let set = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(found(&set, A));
    assert!(matches!(set.get(B), Lookup::Unknown));
    idp.control().publish(&[Key::A, Key::B]);
    time.advance(REFETCH_SECS);
    let set = client.keys_for_token(&token_naming(B)).await.unwrap();
    assert!(found(&set, A) && found(&set, B));
    let with_settings = Settings::new(idp.issuer(), WEB, SECRET, REDIRECT).unwrap();
    assert_eq!(with_settings.issuer(), idp.issuer());
}

#[test]
fn the_hint_reads_the_kid_of_a_small_well_formed_header_and_nothing_else() {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let header = |text: &str| format!("{}.e30.c2ln", b64.encode(text));
    assert_eq!(kid_hint(&token_naming("k1")).as_deref(), Some("k1"));
    assert_eq!(kid_hint(&header(r#"{"kid":"x"}"#)).as_deref(), Some("x"));
    // A kid of exactly the longest size, and one byte more.
    let longest = "k".repeat(256);
    assert_eq!(
        kid_hint(&header(&format!(r#"{{"kid":"{longest}"}}"#))).as_deref(),
        Some(longest.as_str())
    );
    assert_eq!(
        kid_hint(&header(&format!(r#"{{"kid":"{}"}}"#, "k".repeat(257)))),
        None
    );
    for text in [
        r#"{"alg":"RS256"}"#,
        r#"{"kid":""}"#,
        r#"{"kid":null}"#,
        r#"{"kid":7}"#,
        r#"{"kid":["a"]}"#,
        r#"{"kid":{"a":1}}"#,
        r#"{"kid":"a","kid":"b"}"#,
        r#"["kid"]"#,
        r#""kid""#,
        "null",
        "",
        r#"{"kid":"a"} x"#,
    ] {
        assert_eq!(kid_hint(&header(text)), None, "{text}");
    }
    // A header over 1,024 bytes of text is not looked at.
    let long = format!(r#"{{"kid":"a","pad":"{}"}}"#, "p".repeat(900));
    assert!(b64.encode(&long).len() > 1024);
    assert_eq!(kid_hint(&header(&long)), None);
    for token in [
        "",
        ".",
        "..",
        "not base64!.e30.c2ln",
        "a",
        "====",
        "\u{e9}.e30.c2ln",
    ] {
        assert_eq!(kid_hint(token), None, "{token:?}");
    }
}

#[tokio::test]
async fn a_token_the_hint_cannot_read_is_answered_from_the_held_set_with_no_call() {
    let (served, client, _) = with(&[Key::A]).await;
    client.keys(None).await.unwrap();
    for token in ["", "garbage", "a.b.c", &token_naming(A)[..10]] {
        let set = client.keys_for_token(token).await.unwrap();
        assert!(found(&set, A));
    }
    assert_eq!(served.key_requests(), 1);
}
