//! What `/authorize` refuses, and where each refusal goes.

mod common;

use common::*;
use meldframe_fake_idp::{FakeIdp, Person, Reply};

/// The authorization request of the web client, with one parameter changed or dropped, as the query text.
fn query(change: impl Fn(&mut Vec<(String, String)>)) -> String {
    let attempt = attempt();
    let mut params: Vec<(String, String)> = [
        ("response_type", "code"),
        ("client_id", WEB),
        ("redirect_uri", WEB_REDIRECT),
        ("scope", "openid"),
        ("state", "s-1"),
        ("nonce", "n-1"),
        ("code_challenge", &attempt.challenge()),
        ("code_challenge_method", "S256"),
    ]
    .iter()
    .map(|(n, v)| (n.to_string(), v.to_string()))
    .collect();
    change(&mut params);
    serde_urlencoded::to_string(&params).unwrap()
}

fn set(name: &'static str, value: &'static str) -> impl Fn(&mut Vec<(String, String)>) {
    move |p| {
        p.iter_mut()
            .filter(|(n, _)| n == name)
            .for_each(|(_, v)| *v = value.to_owned())
    }
}

async fn go(idp: &FakeIdp, q: &str) -> Reply {
    get_url(&format!("{}?{q}", idp.url("/authorize"))).await
}

#[tokio::test]
async fn authorize_sends_an_error_to_the_redirect_address_only_once_that_address_is_known_to_be_good()
 {
    let idp = start().await;
    // No redirect, whatever the rest says: an unknown client, an address that is not registered or not exact, a
    // repeated parameter, no query.
    for q in [
        query(set("client_id", "nobody")),
        query(set("redirect_uri", "https://evil.example/cb")),
        query(set(
            "redirect_uri",
            "https://meldframe.example/v1/auth/callback/",
        )),
        query(|p| p.push(("state".into(), "second".into()))),
        query(|p| p.retain(|(n, _)| n != "redirect_uri")),
        String::new(),
    ] {
        let reply = go(&idp, &q).await;
        assert_eq!((reply.status, reply.header("location")), (400, None), "{q}");
    }
    // An error to the good address, with the state as it came and the issuer (RFC 9207).
    for (what, q, code) in [
        (
            "no PKCE",
            query(|p| p.retain(|(n, _)| !n.starts_with("code_challenge"))),
            "invalid_request",
        ),
        (
            "plain PKCE",
            query(set("code_challenge_method", "plain")),
            "invalid_request",
        ),
        (
            "a short challenge",
            query(set("code_challenge", "short")),
            "invalid_request",
        ),
        (
            "the implicit flow",
            query(set("response_type", "token")),
            "unsupported_response_type",
        ),
        (
            "an unknown scope",
            query(set("scope", "openid admin")),
            "invalid_scope",
        ),
        (
            "a tier word that is not served",
            query(set("scope", "openid meldframe:read")),
            "invalid_scope",
        ),
        (
            "an empty scope word",
            query(set("scope", "openid  profile")),
            "invalid_scope",
        ),
        (
            "a resource with a fragment",
            query(|p| p.push(("resource".into(), "https://r.example/mcp#x".into()))),
            "invalid_target",
        ),
        (
            "a resource that is no address",
            query(|p| p.push(("resource".into(), "mcp".into()))),
            "invalid_target",
        ),
    ] {
        let back = returned(&go(&idp, &q).await);
        assert_eq!(back["error"], code, "{what}");
        assert_eq!(
            (back["state"].as_str(), back["iss"].as_str()),
            ("s-1", idp.issuer()),
            "{what}"
        );
        assert!(!back.contains_key("code"), "{what}");
    }
}

#[tokio::test]
async fn a_person_who_cancels_is_access_denied() {
    let idp = start().await;
    idp.control().person(None);
    let back = returned(&go(&idp, &query(|_| {})).await);
    assert_eq!(
        (back["error"].as_str(), back["state"].as_str()),
        ("access_denied", "s-1")
    );
    idp.control().person(Some(Person {
        sub: "gh_other".into(),
        name: "Other".into(),
    }));
    let keys = jwks(&idp).await;
    let login = web_login(&idp).await;
    let id = check_id(
        &idp,
        &keys,
        &text(&login.tokens, "id_token"),
        &login.redeemed,
        NOW,
    )
    .unwrap();
    assert_eq!(id.subject(), "gh_other");
}
