//! What `/token` refuses: a bad client, a bad grant, a bad form.

mod common;

use common::*;
use meldframe_fake_idp::{Client, Clock, FakeIdp, Reply, Settings, request};
use std::time::Duration;

/// A code of `client` for `RESOURCE`, and the verifier of the attempt it was asked with.
async fn new_code(idp: &FakeIdp, client: &str, redirect: &str) -> (String, String) {
    let a = attempt();
    let back = returned(
        &get_url(&auth_url(
            idp,
            client,
            redirect,
            &["openid"],
            &a,
            Some(RESOURCE),
        ))
        .await,
    );
    (back["code"].clone(), a.verifier().expose().to_owned())
}

async fn exchange(
    idp: &FakeIdp,
    auth: Option<(&str, &str)>,
    code: &str,
    verifier: &str,
    redirect: &str,
) -> Reply {
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect),
        ("code_verifier", verifier),
    ];
    post_token(idp, auth, &form).await
}

fn error_of(reply: &Reply) -> (u16, String) {
    (
        reply.status,
        reply.json()["error"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}

#[tokio::test]
async fn the_token_endpoint_refuses_a_bad_client() {
    let idp = start().await;
    let (code, verifier) = new_code(&idp, WEB, WEB_REDIRECT).await;
    // A wrong secret, no secret for a confidential client, a secret for a public one, an unknown id.
    for auth in [
        Some((WEB, "wrong")),
        None,
        Some((AGENT, "any")),
        Some(("nobody", SECRET)),
    ] {
        let reply = exchange(&idp, auth, &code, &verifier, WEB_REDIRECT).await;
        assert_eq!(error_of(&reply), (401, "invalid_client".into()), "{auth:?}");
    }
    // None of those spent the code.
    assert_eq!(
        exchange(&idp, Some((WEB, SECRET)), &code, &verifier, WEB_REDIRECT)
            .await
            .status,
        200
    );
}

#[tokio::test]
async fn a_code_is_used_once_whatever_the_first_use_came_to() {
    let idp = start().await;
    let web = Some((WEB, SECRET));
    let invalid = (400, "invalid_grant".to_owned());
    // A wrong verifier and another redirect address spend the code, as a second good use is refused.
    let (code, verifier) = new_code(&idp, WEB, WEB_REDIRECT).await;
    assert_eq!(
        error_of(&exchange(&idp, web, &code, &"x".repeat(43), WEB_REDIRECT).await),
        invalid
    );
    assert_eq!(
        error_of(&exchange(&idp, web, &code, &verifier, WEB_REDIRECT).await),
        invalid
    );
    let (code, verifier) = new_code(&idp, WEB, WEB_REDIRECT).await;
    let other = "https://meldframe.example/other";
    assert_eq!(
        error_of(&exchange(&idp, web, &code, &verifier, other).await),
        invalid
    );
    assert_eq!(
        error_of(&exchange(&idp, web, &code, &verifier, WEB_REDIRECT).await),
        invalid
    );
    // A good use, then the replay; a code no one made; a verifier that is not a verifier.
    let (code, verifier) = new_code(&idp, WEB, WEB_REDIRECT).await;
    assert_eq!(
        exchange(&idp, web, &code, &verifier, WEB_REDIRECT)
            .await
            .status,
        200
    );
    assert_eq!(
        error_of(&exchange(&idp, web, &code, &verifier, WEB_REDIRECT).await),
        invalid
    );
    assert_eq!(
        error_of(&exchange(&idp, web, "nonsense", &verifier, WEB_REDIRECT).await),
        invalid
    );
    let (code, _) = new_code(&idp, WEB, WEB_REDIRECT).await;
    assert_eq!(
        error_of(&exchange(&idp, web, &code, "short", WEB_REDIRECT).await),
        invalid
    );
}

#[tokio::test]
async fn a_code_belongs_to_the_client_it_was_made_for_even_when_the_redirect_address_is_shared() {
    let mut settings = Settings::new(vec![
        Client::confidential("client_one", "secret-one").redirect(WEB_REDIRECT),
        Client::confidential("client_two", "secret-two").redirect(WEB_REDIRECT),
    ]);
    settings.clock = Clock::fixed(NOW);
    let idp = FakeIdp::start(settings).await.unwrap();
    let (code, verifier) = new_code(&idp, "client_one", WEB_REDIRECT).await;
    let two = Some(("client_two", "secret-two"));
    let reply = exchange(&idp, two, &code, &verifier, WEB_REDIRECT).await;
    assert_eq!(error_of(&reply), (400, "invalid_grant".into()));
}

#[tokio::test]
async fn a_code_lives_a_minute_and_belongs_to_its_resource() {
    let idp = start().await;
    let web = Some((WEB, SECRET));
    let (code, verifier) = new_code(&idp, WEB, WEB_REDIRECT).await;
    idp.control().clock().set(NOW + 61);
    assert_eq!(
        error_of(&exchange(&idp, web, &code, &verifier, WEB_REDIRECT).await),
        (400, "invalid_grant".into())
    );
    idp.control().clock().set(NOW);
    let (code, verifier) = new_code(&idp, WEB, WEB_REDIRECT).await;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", WEB_REDIRECT),
        ("code_verifier", &verifier),
        ("resource", "https://other.example/mcp"),
    ];
    assert_eq!(
        error_of(&post_token(&idp, web, &form).await),
        (400, "invalid_target".into())
    );
}

#[tokio::test]
async fn the_token_endpoint_refuses_a_bad_form() {
    let idp = start().await;
    let wait = Duration::from_secs(5);
    let url = idp.url("/token");
    let json = request(
        "POST",
        &url,
        &[("Content-Type", "application/json")],
        b"{}",
        wait,
    )
    .await
    .unwrap();
    assert_eq!(error_of(&json), (400, "invalid_request".into()));
    let basic = format!("Basic {}", base64_of(&format!("{WEB}:{SECRET}")));
    let h = [
        ("Content-Type", "application/x-www-form-urlencoded"),
        ("Authorization", basic.as_str()),
    ];
    let twice = request(
        "POST",
        &url,
        &h,
        b"grant_type=refresh_token&grant_type=refresh_token",
        wait,
    )
    .await
    .unwrap();
    assert_eq!(error_of(&twice), (400, "invalid_request".into()));
    let other = post_token(&idp, Some((WEB, SECRET)), &[("grant_type", "password")]).await;
    assert_eq!(error_of(&other), (400, "unsupported_grant_type".into()));
    // A secret in the header and in the body is two credentials: refused (RFC 6749 section 2.3).
    let both = request(
        "POST",
        &url,
        &h,
        format!("grant_type=refresh_token&client_secret={SECRET}").as_bytes(),
        wait,
    )
    .await
    .unwrap();
    assert_eq!(both.status, 401);
    let big = request("POST", &url, &h, &vec![b'a'; 20 * 1024], wait)
        .await
        .unwrap();
    assert_eq!(big.status, 413);
}

#[tokio::test]
async fn the_content_type_of_a_form_is_read_as_a_media_type() {
    let idp = start().await;
    let wait = Duration::from_secs(5);
    let url = idp.url("/token");
    let basic = format!("Basic {}", base64_of(&format!("{WEB}:{SECRET}")));
    let body = b"grant_type=refresh_token&refresh_token=unknown";
    let form = "application/x-www-form-urlencoded";
    let ask = |types: Vec<String>| {
        let url = url.clone();
        let basic = basic.clone();
        async move {
            let mut h = vec![("Authorization", basic.as_str())];
            h.extend(types.iter().map(|t| ("Content-Type", t.as_str())));
            error_of(&request("POST", &url, &h, body, wait).await.unwrap())
        }
    };
    // The form is read: the answer is about the refresh token, which does not exist.
    for kind in [
        form.to_owned(),
        form.to_uppercase(),
        format!("{form}; charset=UTF-8"),
        format!("{form};charset=utf-8"),
        format!("{form} ; charset=utf-8"),
    ] {
        let got = ask(vec![kind.clone()]).await;
        assert_eq!(got, (400, "invalid_grant".into()), "{kind}");
    }
    // Not the media type, or not one that can be told: refused as a bad request before the form is read.
    for kind in [
        format!("{form}x"),
        format!("{form}-evil"),
        format!("x{form}"),
        format!("text/plain; {form}"),
        format!("text/plain;x={form}"),
        String::new(),
    ] {
        let got = ask(vec![kind.clone()]).await;
        assert_eq!(got, (400, "invalid_request".into()), "{kind:?}");
    }
    // Two Content-Type headers are two answers to one question.
    let got = ask(vec![form.to_owned(), form.to_owned()]).await;
    assert_eq!(got, (400, "invalid_request".into()), "two headers");
}

fn base64_of(text: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(text)
}
