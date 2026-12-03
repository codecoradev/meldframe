//! End-session and the back-channel logout it delivers: the consumer's rules (`meldframe-oidc`) accept what the fake
//! sends and the replay set takes it once.

mod common;

use common::receiver::receiver;
use common::*;
use meldframe_fake_idp::FakeIdp;
use meldframe_oidc::{
    AcceptedLogout, Jwks, LogoutError, LogoutRules, ReplaySet, verify_logout_token,
};

fn consume(
    keys: &Jwks,
    issuer: &str,
    token: &str,
    now: u64,
    replay: &mut ReplaySet,
) -> Result<AcceptedLogout, LogoutError> {
    let rules = LogoutRules::new(issuer, WEB, now).unwrap();
    let verified = verify_logout_token(token, keys, &rules)?;
    Ok(replay.accept(verified, now).expect("a first delivery"))
}

fn end_session_url(extra: &[(&str, &str)]) -> String {
    let mut query = vec![("client_id", WEB)];
    query.extend_from_slice(extra);
    format!(
        "/end-session?{}",
        serde_urlencoded::to_string(query).unwrap()
    )
}

async fn signed_in() -> (FakeIdp, common::receiver::Receiver, Login) {
    let rp = receiver().await;
    let idp = start_with(Some(&rp.url)).await;
    let login = web_login(&idp).await;
    (idp, rp, login)
}

#[tokio::test]
async fn end_session_sends_the_web_client_a_logout_token_the_consumer_accepts() {
    let (idp, rp, login) = signed_in().await;
    let keys = jwks(&idp).await;
    let url = end_session_url(&[("post_logout_redirect_uri", SIGNED_OUT), ("state", "s 1")]);
    let reply = get(&idp, &url).await;
    let back = returned(&reply);
    assert_eq!(
        reply.header("location").unwrap().split('?').next(),
        Some(SIGNED_OUT)
    );
    assert_eq!(back["state"], "s 1");
    let posts = rp.posts();
    assert_eq!(posts.len(), 1);
    assert!(posts[0].0.starts_with("application/x-www-form-urlencoded"));
    let token = rp.tokens().remove(0);
    let accepted =
        consume(&keys, idp.issuer(), &token, NOW, &mut ReplaySet::new()).expect("accepted");
    let sid = payload(&text(&login.tokens, "id_token"))["sid"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(accepted.sid(), Some(sid.as_str()));
    assert_eq!(accepted.subject(), Some("gh_person_1"));
    let (head, claims) = (header(&token), payload(&token));
    assert_eq!(head["typ"], "logout+jwt");
    assert_eq!(claims["aud"], WEB);
    assert!(claims.get("nonce").is_none());
    assert_eq!(
        claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(),
        100
    );
}

#[tokio::test]
async fn a_sign_in_ends_once_and_a_second_end_session_sends_nothing() {
    let (idp, rp, _login) = signed_in().await;
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    assert_eq!(rp.tokens().len(), 1);
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    assert_eq!(rp.tokens().len(), 1, "nothing was left to end");
}

#[tokio::test]
async fn a_hint_ends_the_sign_in_it_names_and_no_other() {
    let (idp, rp, first) = signed_in().await;
    let second = web_login(&idp).await;
    let (a, b) = (
        payload(&text(&first.tokens, "id_token"))["sid"]
            .as_str()
            .unwrap()
            .to_owned(),
        payload(&text(&second.tokens, "id_token"))["sid"]
            .as_str()
            .unwrap()
            .to_owned(),
    );
    assert_ne!(a, b);
    let hint = text(&first.tokens, "id_token");
    assert_eq!(
        get(&idp, &end_session_url(&[("id_token_hint", &hint)]))
            .await
            .status,
        200
    );
    let sent = rp.tokens();
    assert_eq!(sent.len(), 1);
    assert_eq!(payload(&sent[0])["sid"], a.as_str());
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    let sent = rp.tokens();
    assert_eq!(sent.len(), 2, "no hint ends the rest");
    assert_eq!(payload(&sent[1])["sid"], b.as_str());
}

#[tokio::test]
async fn a_request_the_fake_cannot_trust_ends_nothing() {
    let (idp, rp, _login) = signed_in().await;
    let hint_text = |payload: &str| {
        let part =
            |v: &str| base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, v);
        format!("{}.{}.{}", part("{}"), part(payload), part("sig"))
    };
    let hint_for = |claims: serde_json::Value| hint_text(&claims.to_string());
    // A member name twice, at the top, in a nested object, and once written with an escape: no reader may choose.
    let repeated = [
        format!(r#"{{"aud":"{WEB}","sid":"sid-evil","sid":"sid-real"}}"#),
        format!(r#"{{"aud":"{WEB}","sid":"sid-1","aud":"{WEB}"}}"#),
        format!(r#"{{"aud":"{WEB}","sid":"sid-1","x":{{"a":1,"a":2}}}}"#),
        format!(r#"{{"aud":"{WEB}","sid":"sid-1","s\u0069d":"sid-2"}}"#),
    ];
    let repeated: Vec<String> = repeated
        .iter()
        .map(|payload| end_session_url(&[("id_token_hint", &hint_text(payload))]))
        .collect();
    let other_clients_id_token = idp.control().id_token(OTHER, "gh_person_1", None);
    let hostile = [
        repeated[0].clone(),
        repeated[1].clone(),
        repeated[2].clone(),
        repeated[3].clone(),
        end_session_url(&[("id_token_hint", &other_clients_id_token)]),
        end_session_url(&[(
            "id_token_hint",
            &hint_for(serde_json::json!({"aud": WEB, "sid": ""})),
        )]),
        end_session_url(&[("id_token_hint", &hint_for(serde_json::json!({"aud": WEB})))]),
        end_session_url(&[(
            "id_token_hint",
            &hint_for(serde_json::json!({"aud": WEB, "sid": 7})),
        )]),
        end_session_url(&[(
            "id_token_hint",
            &hint_for(serde_json::json!({"sid": "sid-1"})),
        )]),
        end_session_url(&[("post_logout_redirect_uri", "https://evil.example/")]),
        end_session_url(&[(
            "post_logout_redirect_uri",
            "https://meldframe.example/signed-out/",
        )]),
        end_session_url(&[("id_token_hint", "not.a.jwt")]),
        end_session_url(&[("id_token_hint", "")]),
        "/end-session?post_logout_redirect_uri=https%3A%2F%2Fmeldframe.example%2Fsigned-out"
            .to_owned(),
        "/end-session?client_id=nobody".to_owned(),
        format!("/end-session?client_id={WEB}&client_id={WEB}"),
        format!("/end-session?client_id={WEB}&state=1&state=2"),
        end_session_url(&[("state", &"x".repeat(9000))]),
    ];
    for url in &hostile {
        let status = get(&idp, url).await.status;
        assert_eq!(status, 400, "{}", &url[..url.len().min(80)]);
    }
    assert!(rp.posts().is_empty(), "no refused request ended a sign-in");
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    assert_eq!(rp.tokens().len(), 1, "the sign-in was still there");
}

#[tokio::test]
async fn signing_out_of_the_provider_leaves_an_agents_grant_alone() {
    let (idp, rp, _login) = signed_in().await;
    let attempt = attempt();
    let url = auth_url(
        &idp,
        AGENT,
        AGENT_REDIRECT,
        &["offline_access"],
        &attempt,
        Some(RESOURCE),
    );
    let back = returned(&get_url(&url).await);
    let reply = post_token(
        &idp,
        None,
        &[
            ("grant_type", "authorization_code"),
            ("code", &back["code"]),
            ("redirect_uri", AGENT_REDIRECT),
            ("code_verifier", attempt.verifier().expose()),
            ("client_id", AGENT),
        ],
    )
    .await;
    let refresh = text(&reply.json(), "refresh_token");
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    assert_eq!(
        rp.tokens().len(),
        1,
        "the agent has no back-channel address: only the web client was told"
    );
    let again = post_token(
        &idp,
        None,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", AGENT),
        ],
    )
    .await;
    assert_eq!(
        again.status, 200,
        "the ADR's default: signing out ends no agent grant"
    );
}

#[tokio::test]
async fn a_delivery_that_fails_is_recorded_and_does_not_fail_the_sign_out() {
    let (idp, rp, _login) = signed_in().await;
    rp.answer(500);
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    let deliveries = idp.control().deliveries();
    assert_eq!(deliveries.len(), 1);
    assert_eq!(deliveries[0].client_id, WEB);
    assert_eq!(deliveries[0].status, Some(500));
    drop(rp);
    let _ = web_login(&idp).await;
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    assert_eq!(
        idp.control().deliveries()[1].status,
        None,
        "nobody was there"
    );
}

#[tokio::test]
async fn an_address_that_is_not_loopback_http_is_never_called() {
    let idp = start_with(Some("https://rp.example/logout")).await;
    let _ = web_login(&idp).await;
    assert_eq!(get(&idp, &end_session_url(&[])).await.status, 200);
    let deliveries = idp.control().deliveries();
    assert_eq!((deliveries.len(), deliveries[0].status), (1, None));
}

#[tokio::test]
async fn a_logout_token_with_only_a_sub_or_only_a_sid_is_one_the_consumer_takes() {
    let (idp, rp, _login) = signed_in().await;
    let keys = jwks(&idp).await;
    let control = idp.control();
    assert!(
        control
            .deliver_logout(WEB, Some("gh_person_1"), None)
            .await
            .is_some()
    );
    assert!(
        control
            .deliver_logout(WEB, None, Some("sid-x"))
            .await
            .is_some()
    );
    assert!(
        control.deliver_logout(WEB, None, None).await.is_none(),
        "nothing says whose sign-in ended"
    );
    assert!(
        control
            .deliver_logout("nobody", Some("gh_person_1"), None)
            .await
            .is_none()
    );
    assert!(
        control
            .deliver_logout(AGENT, Some("gh_person_1"), None)
            .await
            .is_none(),
        "the agent has no address"
    );
    let mut replay = ReplaySet::new();
    let sent = rp.tokens();
    assert_eq!(sent.len(), 2);
    let sub_only = consume(&keys, idp.issuer(), &sent[0], NOW, &mut replay).unwrap();
    assert_eq!(
        (sub_only.subject(), sub_only.sid()),
        (Some("gh_person_1"), None)
    );
    let sid_only = consume(&keys, idp.issuer(), &sent[1], NOW, &mut replay).unwrap();
    assert_eq!((sid_only.subject(), sid_only.sid()), (None, Some("sid-x")));
}
