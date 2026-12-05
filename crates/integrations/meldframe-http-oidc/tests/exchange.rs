//! The code exchange: the request that is sent, every answer the token endpoint can give, and what each comes to for
//! the app. The provider is the fake where it can be and a scripted stub where the fake would never say it.

mod common;

use base64::Engine as _;
use common::stub;
use common::*;
use meldframe_fake_idp::Key;
use meldframe_http_oidc::{ExchangeProblem as X, MAX_CODE, OidcError, Refusal, Settings};
use serde_json::json;

#[tokio::test]
async fn a_sign_in_with_the_fake_gives_the_person_the_provider_signed_in() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let who = login(&client, &idp, &time).await.expect("signed in");
    assert_eq!(who.subject(), "gh_person_1");
    assert!(who.sid().is_some_and(|s| !s.is_empty()));
    assert_eq!(who.name(), Some("Test Person"));
    // The discovery document, the key set and the token: three requests and no more.
    assert_eq!(client.requests_made(), 3);
}

#[tokio::test]
async fn a_second_sign_in_reads_nothing_it_already_has() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    login(&client, &idp, &time).await.unwrap();
    login(&client, &idp, &time).await.unwrap();
    // Discovery and keys from the cache; one token request more (and no more).
    assert_eq!(client.requests_made(), 4);
}

#[tokio::test]
async fn a_burst_of_sign_ins_fetches_the_key_set_once() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let mut backs = Vec::new();
    for i in 0..6u64 {
        backs.push(back_from_login(&client, idp.issuer(), NOW + i).await);
    }
    // Discovery was read once by the authorization URLs; the keys are not read yet.
    assert_eq!(client.requests_made(), 1);
    let mut calls = Vec::new();
    for back in backs {
        let client = client.clone();
        calls.push(tokio::spawn(async move {
            client.sign_in(&back.code, &back.redeemed).await
        }));
    }
    for call in calls {
        call.await.unwrap().expect("signed in");
    }
    // One discovery, one key set, six token requests.
    assert_eq!(client.requests_made(), 1 + 1 + 6);
}

#[tokio::test]
async fn the_request_is_the_code_grant_with_the_verifier_and_a_basic_credential() {
    let (served, client, redeemed, _) =
        scripted(|| stub::json(400, r#"{"error":"invalid_grant"}"#)).await;
    let _ = client.sign_in("the-code~1", &redeemed).await;
    let req = served
        .stub
        .requests()
        .into_iter()
        .find(|r| r.path == "/token")
        .expect("a token request");
    assert_eq!((req.method.as_str(), req.path.as_str()), ("POST", "/token"));
    assert_eq!(
        req.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(req.header("accept"), Some("application/json"));
    assert_eq!(req.header("accept-encoding"), Some("identity"));
    assert!(req.header("cookie").is_none() && req.header("referer").is_none());
    let want = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{WEB}:{SECRET}"))
    );
    assert_eq!(req.header("authorization"), Some(want.as_str()));
    let form = req.form();
    let mut names: Vec<&str> = form.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["code", "code_verifier", "grant_type", "redirect_uri"],
        "no client id, secret or resource in the body"
    );
    assert_eq!(form["grant_type"], "authorization_code");
    assert_eq!(form["code"], "the-code~1");
    assert_eq!(form["redirect_uri"], REDIRECT);
    assert_eq!(form["code_verifier"], redeemed.verifier().expose());
    // The secret is nowhere but the one header.
    let raw = format!("{:?}", served.stub.requests());
    assert_eq!(raw.matches(SECRET).count(), 0, "{raw}");
}

#[tokio::test]
async fn the_basic_credential_encodes_each_part_as_a_form_value_before_the_colon_joins_them() {
    let served = Served::start(&[Key::A]).await;
    served.answer_token(|| stub::json(400, r#"{"error":"invalid_grant"}"#));
    let time = Time::at(NOW);
    for (id, secret) in [
        ("a:b", "s:e:c"),
        ("id%41", "100%"),
        ("a+b", "x y"),
        ("a&b=c", "p@ss word:%+&=\u{e9}\u{1f600}"),
        ("plain", "plain"),
    ] {
        let settings = Settings::new(served.issuer(), id, secret, REDIRECT).unwrap();
        let client = client_with(settings, &time);
        let _ = client
            .sign_in("c", &offline_redeemed(served.issuer(), NOW))
            .await;
        let req = served
            .stub
            .requests()
            .into_iter()
            .rev()
            .find(|r| r.path == "/token")
            .unwrap();
        let encode =
            |v: &str| serde_urlencoded::to_string([("v", v)]).unwrap()["v=".len()..].to_owned();
        let want = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!(
                "{}:{}",
                encode(id),
                encode(secret)
            ))
        );
        assert_eq!(
            req.header("authorization"),
            Some(want.as_str()),
            "{id} {secret}"
        );
    }
}

#[tokio::test]
async fn a_provider_that_takes_only_the_post_method_gets_the_credential_in_the_body_and_none_in_a_header()
 {
    let served = Served::start_tweaked(&[Key::A], |doc| {
        doc["token_endpoint_auth_methods_supported"] = json!(["client_secret_post"]);
    })
    .await;
    served.answer_token(|| stub::json(400, r#"{"error":"invalid_grant"}"#));
    let time = Time::at(NOW);
    let client = client(served.issuer(), &time);
    let _ = client
        .sign_in("c", &offline_redeemed(served.issuer(), NOW))
        .await;
    let req = served
        .stub
        .requests()
        .into_iter()
        .find(|r| r.path == "/token")
        .unwrap();
    assert!(req.header("authorization").is_none());
    let form = req.form();
    assert_eq!(form["client_id"], WEB);
    assert_eq!(form["client_secret"], SECRET);
    assert_eq!(form["grant_type"], "authorization_code");
}

#[tokio::test]
async fn the_verifier_sent_is_the_one_of_the_attempt_that_asked() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let one = back_from_login(&client, idp.issuer(), NOW).await;
    let two = back_from_login(&client, idp.issuer(), NOW).await;
    // The code of one attempt with the verifier of another is a code that does not match its challenge.
    let error = err(client.sign_in(&one.code, &two.redeemed).await);
    assert_eq!(error, refused(Refusal::InvalidGrant));
    assert_eq!(error.login_error(), "exchange");
}

#[tokio::test]
async fn a_code_is_spent_by_its_first_exchange() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let back = back_from_login(&client, idp.issuer(), NOW).await;
    client
        .sign_in(&back.code, &back.redeemed)
        .await
        .expect("the first");
    let error = err(client.sign_in(&back.code, &back.redeemed).await);
    assert_eq!(error, refused(Refusal::InvalidGrant));
}

#[tokio::test]
async fn a_code_that_could_not_be_issued_is_refused_before_any_call() {
    let (served, client, redeemed, _) =
        scripted(|| stub::json(400, r#"{"error":"invalid_grant"}"#)).await;
    for code in [
        String::new(),
        "x".repeat(MAX_CODE + 1),
        "has space".to_owned(),
        "tab\there".to_owned(),
        "new\nline".to_owned(),
        "nul\0".to_owned(),
        "caf\u{e9}".to_owned(),
        "\u{1f600}".to_owned(),
        "del\u{7f}".to_owned(),
        "trailing ".to_owned(),
    ] {
        let error = err(client.sign_in(&code, &redeemed).await);
        assert_eq!(error, OidcError::Exchange(X::CodeInvalid), "{code:?}");
        assert_eq!(error.login_error(), "exchange");
    }
    assert_eq!(
        client.requests_made(),
        0,
        "no call, not even for the discovery document"
    );
    assert_eq!(served.stub.count(), 0);
    // The longest and the shortest that are allowed do reach the provider.
    for code in [
        "x".repeat(MAX_CODE),
        "x".to_owned(),
        "~!#$%&'()*+,-./:;<=>?@[]^_`{|}".to_owned(),
    ] {
        let error = err(client.sign_in(&code, &redeemed).await);
        assert_eq!(error, refused(Refusal::InvalidGrant), "{code:?}");
    }
    assert_eq!(served.token_requests(), 3);
}

#[tokio::test]
async fn a_code_that_is_form_special_is_sent_as_one_value() {
    let (served, client, redeemed, _) =
        scripted(|| stub::json(400, r#"{"error":"invalid_grant"}"#)).await;
    let code = "a&grant_type=password&client_id=x%20y+z=";
    let _ = client.sign_in(code, &redeemed).await;
    let req = served
        .stub
        .requests()
        .into_iter()
        .find(|r| r.path == "/token")
        .unwrap();
    let form = req.form();
    assert_eq!(form["code"], code);
    assert_eq!(form["grant_type"], "authorization_code");
    assert_eq!(form.len(), 4);
}
