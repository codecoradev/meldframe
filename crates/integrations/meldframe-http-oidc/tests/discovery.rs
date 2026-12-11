//! The discovery document: read from the fake and from a stub that serves a changed one, held to the rules of
//! `discovery.rs`, and cached.

mod common;

use common::*;
use meldframe_http_oidc::{
    Cause, ClientAuth, DocumentProblem as P, Endpoint as E, OidcError, Settings, SettingsError,
};
use serde_json::json;

fn is(error: OidcError, problem: P) {
    assert_eq!(error, OidcError::Document(problem));
}

#[tokio::test]
async fn the_fake_discovery_gives_the_endpoints_and_is_read_once() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let found = client.discovery().await.expect("a document");
    assert_eq!(found.authorization_endpoint(), idp.url("/authorize"));
    assert_eq!(found.token_endpoint(), idp.url("/token"));
    assert_eq!(found.jwks_uri(), idp.url("/jwks.json"));
    assert_eq!(
        found.end_session_endpoint(),
        Some(idp.url("/end-session").as_str())
    );
    assert_eq!(found.client_auth(), ClientAuth::Basic);
    assert!(found.iss_in_response());
    assert_eq!(client.requests_made(), 1);
    // A second call, and a clone, are answered from the cache.
    client.discovery().await.unwrap();
    client.clone().discovery().await.unwrap();
    assert_eq!(client.requests_made(), 1);
}

#[tokio::test]
async fn the_request_is_a_plain_get_that_asks_for_json_and_no_encoding() {
    let stub = discovery_stub(|_, _| {}).await;
    let time = Time::at(NOW);
    client(&stub.issuer, &time).discovery().await.unwrap();
    let seen = stub.requests();
    assert_eq!(seen.len(), 1);
    let req = &seen[0];
    assert_eq!(
        (req.method.as_str(), req.path.as_str()),
        ("GET", "/.well-known/openid-configuration")
    );
    assert_eq!(req.header("accept"), Some("application/json"));
    assert_eq!(req.header("accept-encoding"), Some("identity"));
    for name in ["authorization", "cookie", "referer", "content-type"] {
        assert!(req.header(name).is_none(), "{name} must not be sent");
    }
    assert!(req.body.is_empty());
}

#[tokio::test]
async fn an_issuer_with_a_path_or_a_trailing_slash_has_its_document_under_it() {
    for (suffix, asked) in [
        (
            "/tenant/one",
            "/tenant/one/.well-known/openid-configuration",
        ),
        ("/tenant/", "/tenant/.well-known/openid-configuration"),
        ("/", "/.well-known/openid-configuration"),
    ] {
        let stub = stub::Stub::start_with(move |base| {
            let issuer = format!("{base}{suffix}");
            let base = base.to_owned();
            Box::new(move |req| {
                // The endpoints are on the origin of the issuer, at the root; only the issuer has the path.
                let mut doc = discovery_doc(&base);
                doc["issuer"] = json!(issuer);
                if req.path == asked {
                    stub::json(200, &doc.to_string())
                } else {
                    stub::reply(404, &[], b"")
                }
            })
        })
        .await;
        let time = Time::at(NOW);
        let issuer = format!("{}{suffix}", stub.issuer);
        let settings = Settings::new(&issuer, WEB, SECRET, REDIRECT).unwrap();
        let found = client_with(settings, &time).discovery().await;
        assert!(found.is_ok(), "{suffix}: {found:?}");
        assert_eq!(stub.requests()[0].path, asked);
    }
}

#[tokio::test]
async fn localhost_is_the_loopback_address() {
    let stub = discovery_stub(|doc, issuer| {
        let on_localhost = issuer.replace("127.0.0.1", "localhost");
        for name in [
            "issuer",
            "authorization_endpoint",
            "token_endpoint",
            "jwks_uri",
            "end_session_endpoint",
        ] {
            let tail = doc[name]
                .as_str()
                .unwrap()
                .strip_prefix(issuer)
                .unwrap()
                .to_owned();
            doc[name] = json!(format!("{on_localhost}{tail}"));
        }
    })
    .await;
    let time = Time::at(NOW);
    let issuer = stub.issuer.replace("127.0.0.1", "localhost");
    let found = client(&issuer, &time).discovery().await;
    assert!(found.is_ok(), "{found:?}");
    assert_eq!(stub.count(), 1);
}

#[tokio::test]
async fn an_issuer_that_differs_by_one_byte_is_not_the_issuer() {
    for change in [
        |i: &str| format!("{i}/"),
        |i: &str| i.replace("http://", "http://user@"),
        |i: &str| i.replace("127.0.0.1", "localhost"),
        |i: &str| format!("{i}/other"),
        |i: &str| i.to_uppercase(),
        |_: &str| String::new(),
    ] {
        let error = discovery_error(move |doc, issuer| doc["issuer"] = json!(change(issuer))).await;
        is(error, P::DiscoveryIssuer);
    }
}

#[tokio::test]
async fn a_missing_or_mistyped_issuer_is_a_malformed_document() {
    for issuer in [
        None,
        Some(json!(7)),
        Some(json!(null)),
        Some(json!(["x"])),
        Some(json!({})),
    ] {
        let error = discovery_error(move |doc, _| match &issuer {
            Some(value) => doc["issuer"] = value.clone(),
            None => {
                doc.as_object_mut().unwrap().remove("issuer");
            }
        })
        .await;
        is(error, P::DiscoveryMalformed);
    }
}

#[tokio::test]
async fn each_endpoint_that_is_missing_or_mistyped_is_a_malformed_document() {
    for name in ["authorization_endpoint", "token_endpoint", "jwks_uri"] {
        for value in [None, Some(json!(1)), Some(json!(null)), Some(json!(["a"]))] {
            let (field, value) = (name.to_owned(), value.clone());
            let error = discovery_error(move |doc, _| match &value {
                Some(v) => doc[&field] = v.clone(),
                None => {
                    doc.as_object_mut().unwrap().remove(&field);
                }
            })
            .await;
            is(error, P::DiscoveryMalformed);
        }
    }
    // The end-session endpoint is optional, and a bad one is not left out: it is refused (fail closed).
    let error = discovery_error(|doc, _| doc["end_session_endpoint"] = json!(5)).await;
    is(error, P::DiscoveryMalformed);
    let error =
        discovery_error(|doc, _| doc["end_session_endpoint"] = json!("http://127.0.0.1:1/x?y"))
            .await;
    is(error, P::DiscoveryEndpoint(E::EndSession));
    let optional = discovery_stub(|doc, _| {
        doc.as_object_mut().unwrap().remove("end_session_endpoint");
    })
    .await;
    let time = Time::at(NOW);
    let found = client(&optional.issuer, &time).discovery().await.unwrap();
    assert_eq!(found.end_session_endpoint(), None);
}

#[tokio::test]
async fn an_endpoint_that_is_not_a_plain_address_is_refused_by_name() {
    let bad = [
        "http://127.0.0.1:1/token?x=1",
        "http://127.0.0.1:1/token#f",
        "http://user:pw@127.0.0.1:1/token",
        "http://127.0.0.1:1/to%6ben",
        "http://127.0.0.1:1/a b",
        "http://example.com/token",
        "http://10.0.0.1/token",
        "ftp://127.0.0.1:1/token",
        "//127.0.0.1:1/token",
        "/token",
        "",
        "http://127.0.0.1:0/token",
        "http://127.0.0.1:99999/token",
        "http://127.0.0.1:1/..",
        "http://127.0.0.1:1/\u{e9}",
    ];
    for (name, endpoint) in [
        ("authorization_endpoint", E::Authorization),
        ("token_endpoint", E::Token),
        ("jwks_uri", E::JwksUri),
        ("end_session_endpoint", E::EndSession),
    ] {
        for url in bad {
            let field = name.to_owned();
            let error = discovery_error(move |doc, _| doc[&field] = json!(url)).await;
            is(error, P::DiscoveryEndpoint(endpoint));
        }
    }
}

#[tokio::test]
async fn an_https_endpoint_is_another_origin_than_a_loopback_issuer_and_one_that_is_no_name_is_no_address()
 {
    for (name, endpoint) in [
        ("authorization_endpoint", E::Authorization),
        ("token_endpoint", E::Token),
        ("jwks_uri", E::JwksUri),
    ] {
        // A good https address, and it is not the origin of the issuer: the secret does not go there.
        let field = name.to_owned();
        let error =
            discovery_error(move |doc, _| doc[&field] = json!("https://gatehouse.example/x")).await;
        is(error, P::DiscoveryOrigin(endpoint));
        // An https address that is no name is not an address at all.
        for bad in [
            "https://127.0.0.1/x",
            "https://[::1]/x",
            "https://localhost/x",
            "https://user@gatehouse.example/x",
        ] {
            let field = name.to_owned();
            let error = discovery_error(move |doc, _| doc[&field] = json!(bad)).await;
            is(error, P::DiscoveryEndpoint(endpoint));
        }
    }
}

#[tokio::test]
async fn an_endpoint_on_another_origin_than_the_issuer_is_refused_by_name() {
    for (name, endpoint) in [
        ("authorization_endpoint", E::Authorization),
        ("token_endpoint", E::Token),
        ("jwks_uri", E::JwksUri),
        ("end_session_endpoint", E::EndSession),
    ] {
        // Another port, and another spelling of the loopback address, are other origins.
        for other in [
            "http://127.0.0.1:1/x",
            "http://localhost:1/x",
            "http://[::1]:1/x",
        ] {
            let field = name.to_owned();
            let error = discovery_error(move |doc, _| doc[&field] = json!(other)).await;
            is(error, P::DiscoveryOrigin(endpoint));
        }
    }
}

#[tokio::test]
async fn another_origin_is_allowed_when_the_settings_say_so_and_still_has_to_be_a_plain_address() {
    // The token endpoint is the fake; the discovery document is a stub's.
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let token = idp.url("/token");
    let stub = discovery_stub(move |doc, _| doc["token_endpoint"] = json!(token)).await;
    let allowed = settings_for(&stub.issuer).allow_other_origins();
    let found = client_with(allowed.clone(), &time)
        .discovery()
        .await
        .expect("allowed");
    assert_eq!(found.token_endpoint(), idp.url("/token"));
    let strict = client(&stub.issuer, &time);
    is(err(strict.discovery().await), P::DiscoveryOrigin(E::Token));
    // Allowed is not unchecked: a host that is not loopback is no address this build can reach.
    let stub =
        discovery_stub(|doc, _| doc["token_endpoint"] = json!("http://example.com/token")).await;
    let allowed = settings_for(&stub.issuer).allow_other_origins();
    let error = err(client_with(allowed, &time).discovery().await);
    is(error, P::DiscoveryEndpoint(E::Token));
}

#[tokio::test]
async fn what_the_client_needs_is_ruled_out_only_by_a_list_that_leaves_it_out() {
    is(
        discovery_error(|doc, _| doc["response_types_supported"] = json!(["id_token", "token"]))
            .await,
        P::DiscoveryResponseType,
    );
    is(
        discovery_error(|doc, _| doc["response_types_supported"] = json!([])).await,
        P::DiscoveryResponseType,
    );
    is(
        discovery_error(|doc, _| doc["code_challenge_methods_supported"] = json!(["plain"])).await,
        P::DiscoveryPkce,
    );
    is(
        discovery_error(|doc, _| doc["code_challenge_methods_supported"] = json!([])).await,
        P::DiscoveryPkce,
    );
    is(
        discovery_error(|doc, _| {
            doc["id_token_signing_alg_values_supported"] = json!(["ES256", "HS256"])
        })
        .await,
        P::DiscoveryAlgorithm,
    );
    is(
        discovery_error(|doc, _| {
            doc["token_endpoint_auth_methods_supported"] = json!(["none", "private_key_jwt"])
        })
        .await,
        P::DiscoveryClientAuth,
    );
    is(
        discovery_error(|doc, _| doc["token_endpoint_auth_methods_supported"] = json!([])).await,
        P::DiscoveryClientAuth,
    );
    // A list that is not an array of strings is not read as an empty list or skipped.
    for name in [
        "response_types_supported",
        "code_challenge_methods_supported",
        "id_token_signing_alg_values_supported",
        "token_endpoint_auth_methods_supported",
    ] {
        for value in [
            json!("code"),
            json!(7),
            json!({"a": 1}),
            json!([1]),
            json!(["code", null]),
            json!(null),
        ] {
            let field = name.to_owned();
            is(
                discovery_error(move |doc, _| doc[&field] = value.clone()).await,
                P::DiscoveryMalformed,
            );
        }
    }
    // Left out, each rules nothing out.
    let stub = discovery_stub(|doc, _| {
        let doc = doc.as_object_mut().unwrap();
        for name in [
            "response_types_supported",
            "code_challenge_methods_supported",
            "id_token_signing_alg_values_supported",
            "token_endpoint_auth_methods_supported",
            "authorization_response_iss_parameter_supported",
        ] {
            doc.remove(name);
        }
    })
    .await;
    let time = Time::at(NOW);
    let found = client(&stub.issuer, &time)
        .discovery()
        .await
        .expect("a document");
    assert_eq!(found.client_auth(), ClientAuth::Basic);
    assert!(!found.iss_in_response());
}

#[tokio::test]
async fn the_authentication_method_is_basic_unless_the_provider_only_takes_post() {
    for (methods, want) in [
        (
            json!(["client_secret_post", "client_secret_basic"]),
            ClientAuth::Basic,
        ),
        (json!(["client_secret_basic"]), ClientAuth::Basic),
        (json!(["none", "client_secret_basic"]), ClientAuth::Basic),
        (json!(["client_secret_post"]), ClientAuth::Post),
        (json!(["none", "client_secret_post"]), ClientAuth::Post),
    ] {
        let stub = discovery_stub(move |doc, _| {
            doc["token_endpoint_auth_methods_supported"] = methods.clone()
        })
        .await;
        let time = Time::at(NOW);
        let found = client(&stub.issuer, &time).discovery().await.unwrap();
        assert_eq!(found.client_auth(), want);
    }
}

#[tokio::test]
async fn the_iss_parameter_is_true_only_when_the_provider_says_true() {
    for (value, want) in [
        (json!(true), true),
        (json!(false), false),
        (json!("true"), false),
        (json!(1), false),
        (json!(null), false),
    ] {
        let stub = discovery_stub(move |doc, _| {
            doc["authorization_response_iss_parameter_supported"] = value.clone()
        })
        .await;
        let time = Time::at(NOW);
        let found = client(&stub.issuer, &time).discovery().await.unwrap();
        assert_eq!(found.iss_in_response(), want);
    }
}

#[tokio::test]
async fn a_document_that_is_not_one_object_with_no_member_twice_is_not_json_to_the_client() {
    let bodies: Vec<(&str, Vec<u8>)> = vec![
        ("empty", b"".to_vec()),
        ("array", b"[]".to_vec()),
        ("string", b"\"x\"".to_vec()),
        ("null", b"null".to_vec()),
        (
            "truncated",
            br#"{"issuer":"http://127.0.0.1:1","token_endpoint":"#.to_vec(),
        ),
        ("two objects", br#"{"a":1}{"b":2}"#.to_vec()),
        ("trailing text", br#"{"a":1} x"#.to_vec()),
        ("bom", b"\xef\xbb\xbf{\"a\":1}".to_vec()),
        ("not utf-8", b"{\"a\":\"\xff\"}".to_vec()),
        (
            "duplicate member",
            br#"{"issuer":"a","issuer":"b"}"#.to_vec(),
        ),
        ("duplicate member deep", br#"{"x":{"y":1,"y":2}}"#.to_vec()),
        ("html", b"<html>not found</html>".to_vec()),
    ];
    for (name, body) in bodies {
        let stub = stub::Stub::start(move |_| {
            stub::reply(200, &[("Content-Type", "application/json")], &body)
        })
        .await;
        let time = Time::at(NOW);
        let error = err(client(&stub.issuer, &time).discovery().await);
        assert_eq!(error, OidcError::Unavailable(Cause::NotJson), "{name}");
    }
}

#[tokio::test]
async fn a_duplicate_issuer_is_not_read_as_the_last_one() {
    // The attack the strict reader is for: the configured issuer first and another after it, and the reverse.
    for order in [0, 1] {
        let stub = stub::Stub::start_with(move |good| {
            let (first, second) = if order == 0 {
                (good, "https://impostor.example")
            } else {
                ("https://impostor.example", good)
            };
            let body = format!(r#"{{"issuer":"{first}","issuer":"{second}"}}"#);
            Box::new(move |_| stub::json(200, &body))
        })
        .await;
        let time = Time::at(NOW);
        let error = err(client(&stub.issuer, &time).discovery().await);
        assert_eq!(error, OidcError::Unavailable(Cause::NotJson));
    }
}

#[tokio::test]
async fn settings_that_cannot_make_a_client_are_refused_at_start() {
    for issuer in [
        "https://127.0.0.1",
        "https://localhost:8443",
        "http://gatehouse.example",
        "http://gatehouse.example/tenant",
    ] {
        let error = Settings::new(issuer, WEB, SECRET, REDIRECT).unwrap_err();
        assert_eq!(error, SettingsError::Issuer, "{issuer}");
    }
    let message = SettingsError::Issuer.to_string();
    assert!(
        message.contains("https") && message.contains("DNS name") && message.contains("loopback"),
        "{message}"
    );
}
