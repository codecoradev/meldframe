//! What the token endpoint can answer, and what each answer comes to for the app: a refused code, an outage, a
//! response that is no token response, and one that is not JSON.

mod common;

use common::stub;
use common::*;
use meldframe_http_oidc::{Cause, ExchangeProblem as X, OidcError, Refusal};
use serde_json::json;

#[tokio::test]
async fn every_oauth_error_is_a_refused_code_and_the_providers_words_are_dropped() {
    for (word, want) in [
        ("invalid_request", Refusal::InvalidRequest),
        ("invalid_client", Refusal::InvalidClient),
        ("invalid_grant", Refusal::InvalidGrant),
        ("unauthorized_client", Refusal::UnauthorizedClient),
        ("unsupported_grant_type", Refusal::UnsupportedGrantType),
        ("invalid_scope", Refusal::InvalidScope),
        ("access_denied", Refusal::Other),
        ("invalid_target", Refusal::Other),
        ("something_new", Refusal::Other),
        ("", Refusal::Other),
        ("INVALID_GRANT", Refusal::Other),
    ] {
        for status in [400u16, 401, 403] {
            let body = json!({"error": word, "error_description": "the secret of the client is wrong: hunter2"}).to_string();
            let error = answered(move || stub::json(status, &body)).await;
            assert_eq!(error, refused(want), "{status} {word}");
            assert_eq!(error.login_error(), "exchange");
            assert_eq!(error.refusal(), None, "a refused code is not an outage");
            assert!(!error.is_outage());
            let shown = format!("{error} {error:?}");
            assert!(
                !shown.contains("hunter2") && !shown.contains("description"),
                "{shown}"
            );
        }
    }
}

#[tokio::test]
async fn a_provider_that_says_it_failed_or_asks_for_time_is_an_outage_and_not_a_refused_code() {
    for (status, body) in [
        (400u16, r#"{"error":"server_error"}"#),
        (400, r#"{"error":"temporarily_unavailable"}"#),
        (503, r#"{"error":"temporarily_unavailable"}"#),
        (429, r#"{"error":"invalid_request"}"#),
        (429, ""),
        (500, r#"{"error":"invalid_grant"}"#),
    ] {
        let error = answered(move || stub::json(status, body)).await;
        assert_eq!(
            error,
            OidcError::Unavailable(Cause::Server),
            "{status} {body}"
        );
        assert_eq!(error.refusal(), Some("unavailable"));
        assert_eq!(error.login_error(), "unavailable");
    }
}

#[tokio::test]
async fn a_failure_with_no_oauth_error_in_it_is_an_outage() {
    type Case<'a> = (&'a str, u16, Vec<(&'a str, &'a str)>, &'a str, Cause);
    let cases: Vec<Case> = vec![
        (
            "400 empty object",
            400,
            vec![("Content-Type", "application/json")],
            "{}",
            Cause::Status,
        ),
        (
            "400 error not a string",
            400,
            vec![("Content-Type", "application/json")],
            r#"{"error":5}"#,
            Cause::Status,
        ),
        (
            "400 error null",
            400,
            vec![("Content-Type", "application/json")],
            r#"{"error":null}"#,
            Cause::Status,
        ),
        (
            "400 html",
            400,
            vec![("Content-Type", "text/html")],
            "<html>bad</html>",
            Cause::ContentType,
        ),
        ("401 no content type", 401, vec![], "", Cause::ContentType),
        (
            "403 not json",
            403,
            vec![("Content-Type", "application/json")],
            "denied",
            Cause::NotJson,
        ),
        (
            "400 duplicate member",
            400,
            vec![("Content-Type", "application/json")],
            r#"{"error":"invalid_grant","error":"x"}"#,
            Cause::NotJson,
        ),
        (
            "400 array",
            400,
            vec![("Content-Type", "application/json")],
            r#"["invalid_grant"]"#,
            Cause::NotJson,
        ),
        ("502", 502, vec![], "", Cause::Server),
        (
            "500 json",
            500,
            vec![("Content-Type", "application/json")],
            r#"{"error":"invalid_client"}"#,
            Cause::Server,
        ),
        ("204", 204, vec![], "", Cause::Status),
        (
            "201",
            201,
            vec![("Content-Type", "application/json")],
            "{}",
            Cause::Status,
        ),
        (
            "202",
            202,
            vec![("Content-Type", "application/json")],
            "{}",
            Cause::Status,
        ),
        (
            "302",
            302,
            vec![("Location", "http://127.0.0.1:1/x")],
            "",
            Cause::Redirect,
        ),
        (
            "307",
            307,
            vec![("Location", "http://127.0.0.1:1/x")],
            "",
            Cause::Redirect,
        ),
    ];
    for (name, status, headers, body, cause) in cases {
        let (headers, body) = (headers.clone(), body.to_owned());
        let error = answered(move || stub::reply(status, &headers, body.as_bytes())).await;
        assert_eq!(error, OidcError::Unavailable(cause), "{name}");
        assert_eq!(error.refusal(), Some("unavailable"), "{name}");
    }
}

#[tokio::test]
async fn a_good_answer_that_is_not_a_token_response_is_refused_by_name() {
    let id = "a.b.c";
    let cases = vec![
        (
            "no access token",
            json!({"token_type": "Bearer", "id_token": id}),
            X::NoAccessToken,
        ),
        (
            "access token null",
            json!({"access_token": null, "token_type": "Bearer", "id_token": id}),
            X::NoAccessToken,
        ),
        (
            "access token a number",
            json!({"access_token": 7, "token_type": "Bearer", "id_token": id}),
            X::NoAccessToken,
        ),
        (
            "access token empty",
            json!({"access_token": "", "token_type": "Bearer", "id_token": id}),
            X::NoAccessToken,
        ),
        (
            "access token an object",
            json!({"access_token": {}, "token_type": "Bearer", "id_token": id}),
            X::NoAccessToken,
        ),
        (
            "no token type",
            json!({"access_token": "t", "id_token": id}),
            X::TokenType,
        ),
        (
            "token type mac",
            json!({"access_token": "t", "token_type": "mac", "id_token": id}),
            X::TokenType,
        ),
        (
            "token type basic",
            json!({"access_token": "t", "token_type": "Basic", "id_token": id}),
            X::TokenType,
        ),
        (
            "token type a number",
            json!({"access_token": "t", "token_type": 1, "id_token": id}),
            X::TokenType,
        ),
        (
            "token type bearerx",
            json!({"access_token": "t", "token_type": "Bearerx", "id_token": id}),
            X::TokenType,
        ),
        (
            "token type padded",
            json!({"access_token": "t", "token_type": " Bearer", "id_token": id}),
            X::TokenType,
        ),
        (
            "no id token",
            json!({"access_token": "t", "token_type": "Bearer"}),
            X::NoIdToken,
        ),
        (
            "id token null",
            json!({"access_token": "t", "token_type": "Bearer", "id_token": null}),
            X::NoIdToken,
        ),
        (
            "id token empty",
            json!({"access_token": "t", "token_type": "Bearer", "id_token": ""}),
            X::NoIdToken,
        ),
        (
            "id token a number",
            json!({"access_token": "t", "token_type": "Bearer", "id_token": 5}),
            X::NoIdToken,
        ),
        (
            "id token an array",
            json!({"access_token": "t", "token_type": "Bearer", "id_token": ["a.b.c"]}),
            X::NoIdToken,
        ),
    ];
    for (name, body, problem) in cases {
        let body = body.to_string();
        let error = answered(move || stub::json(200, &body)).await;
        assert_eq!(error, OidcError::Exchange(problem), "{name}");
        assert_eq!(error.login_error(), "exchange", "{name}");
        assert!(!error.is_outage(), "{name}");
    }
}

#[tokio::test]
async fn a_token_response_that_is_not_one_json_object_is_an_outage() {
    for (name, headers, body, cause) in [
        (
            "array",
            vec![("Content-Type", "application/json")],
            "[]",
            Cause::NotJson,
        ),
        (
            "empty",
            vec![("Content-Type", "application/json")],
            "",
            Cause::NotJson,
        ),
        (
            "truncated",
            vec![("Content-Type", "application/json")],
            r#"{"access_token":"t","token_type":"Bea"#,
            Cause::NotJson,
        ),
        (
            "duplicate id token",
            vec![("Content-Type", "application/json")],
            r#"{"access_token":"t","token_type":"Bearer","id_token":"a.b.c","id_token":"d.e.f"}"#,
            Cause::NotJson,
        ),
        (
            "html",
            vec![("Content-Type", "text/html")],
            "<html></html>",
            Cause::ContentType,
        ),
        (
            "form encoded",
            vec![("Content-Type", "application/x-www-form-urlencoded")],
            "access_token=t",
            Cause::ContentType,
        ),
        (
            "no type",
            vec![],
            r#"{"access_token":"t"}"#,
            Cause::ContentType,
        ),
        (
            "gzip",
            vec![
                ("Content-Type", "application/json"),
                ("Content-Encoding", "gzip"),
            ],
            "{}",
            Cause::ContentEncoding,
        ),
    ] {
        let body = body.to_owned();
        let error = answered(move || stub::reply(200, &headers, body.as_bytes())).await;
        assert_eq!(error, OidcError::Unavailable(cause), "{name}");
    }
}

#[tokio::test]
async fn what_the_response_says_besides_the_three_members_is_ignored_and_a_good_one_reaches_the_token_rules()
 {
    // `bearer` in any case, and members the client does not read, get through to the ID token, which is nonsense here.
    for token_type in ["Bearer", "bearer", "BEARER", "bEaReR"] {
        let body = json!({
            "access_token": "t", "token_type": token_type, "id_token": "a.b.c",
            "refresh_token": "r", "expires_in": "soon", "scope": 5, "extra": {"a": [1, 2]},
        })
        .to_string();
        let error = answered(move || stub::json(200, &body)).await;
        assert!(
            matches!(error, OidcError::Token(_)),
            "{token_type}: {error:?}"
        );
        assert_eq!(error.login_error(), "token");
    }
}
