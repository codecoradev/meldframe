//! ADR-0022, slice 15b: the challenge of a 401 of `/mcp` (RFC 6750 section 3 and RFC 9728 section 5.1). The whole server as
//! `main.rs` wires it, on a real socket, asked with raw requests (every header kept) and with a real MCP client.

mod agent_world;
mod mcp_common;
mod principal_world;

use agent_world::*;
use meldframe_http::{AuthError, AuthFuture, Authenticator, Credential};
use meldframe_http_agents::TierMode;
use principal_world::{ALL, BEA, Wiring, world_with};
use std::sync::Arc;

const URL: &str = METADATA_URL;

/// What the challenge of each kind says in each mode, written out in full here as well as in the golden files, so a
/// change of one byte is read in a diff of this file and not only of a generated one.
fn expected(mode: TierMode, kind: &str) -> String {
    let scope = match mode {
        TierMode::Off => "",
        TierMode::Required => {
            ", scope=\"offline_access meldframe:read meldframe:change meldframe:delete\""
        }
    };
    match kind {
        "missing" => format!("Bearer resource_metadata=\"{URL}\"{scope}"),
        "invalid" => format!(
            "Bearer error=\"invalid_token\", error_description=\"The access token is not valid.\", resource_metadata=\"{URL}\"{scope}"
        ),
        _ => unreachable!(),
    }
}

/// Every form of "no bearer credential to judge" that a request can take on `/mcp`. Each is one 401 whose challenge has
/// no `error` (RFC 6750 section 3.1), whatever else the request carried.
fn missing_forms() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    vec![
        ("no header at all", vec![]),
        (
            "another scheme",
            vec![("authorization", "Basic dXNlcjpwdw==")],
        ),
        (
            "a lower case scheme that is not bearer",
            vec![("authorization", "token abc")],
        ),
        ("the scheme alone", vec![("authorization", "Bearer")]),
        ("the scheme and a space", vec![("authorization", "Bearer ")]),
        (
            "the scheme and spaces",
            vec![("authorization", "Bearer     ")],
        ),
        ("an empty header", vec![("authorization", "")]),
        (
            "a token with no scheme",
            vec![("authorization", "agent-token-all-0001")],
        ),
        (
            "the same good header twice",
            vec![
                ("authorization", "Bearer agent-token-all-0001"),
                ("authorization", "Bearer agent-token-all-0001"),
            ],
        ),
        (
            "a good header and a bad one",
            vec![
                ("authorization", "Bearer agent-token-all-0001"),
                ("authorization", "Bearer nope"),
            ],
        ),
        (
            "a session cookie and nothing else",
            vec![(
                "cookie",
                "__Host-mf_sid=0123456789abcdef; mf_sid=0123456789abcdef",
            )],
        ),
        (
            "a session cookie beside another scheme",
            vec![
                ("cookie", "__Host-mf_sid=0123456789abcdef"),
                ("authorization", "Digest x"),
            ],
        ),
        (
            "a session cookie from the page of the server",
            vec![
                ("cookie", "__Host-mf_sid=0123456789abcdef"),
                ("origin", ORIGIN),
                ("sec-fetch-site", "same-origin"),
            ],
        ),
    ]
}

/// A token that was sent in the one form that is read, and that the authenticator does not know.
fn invalid_forms() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    vec![
        (
            "an unknown token",
            vec![("authorization", "Bearer not-a-token")],
        ),
        (
            "an unknown token, scheme in capitals",
            vec![("authorization", "BEARER not-a-token")],
        ),
        (
            "an unknown token, scheme in lower case",
            vec![("authorization", "bearer not-a-token")],
        ),
        (
            "a good token with a letter changed",
            vec![("authorization", "Bearer agent-token-all-0002")],
        ),
        (
            "a good token with a space after it",
            vec![("authorization", "Bearer agent-token-all-0001 x")],
        ),
        ("a very long token", vec![("authorization", LONG)]),
    ]
}

const LONG: &str = "Bearer aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn challenge_of(r: &Raw) -> &str {
    r.header("www-authenticate")
        .unwrap_or_else(|| panic!("a 401 with no challenge: {r:?}"))
}

#[tokio::test]
async fn a_request_with_no_credential_to_judge_gets_the_missing_challenge() {
    for mode in [TierMode::Off, TierMode::Required] {
        let h = up(Some(mode)).await;
        for (what, auth) in missing_forms() {
            let r = send(&h, "POST", "/mcp", &mcp_post(&auth), Some(INITIALIZE)).await;
            assert_eq!(r.status, 401, "{what}: {r:?}");
            assert_eq!(challenge_of(&r), expected(mode, "missing"), "{what}");
            assert!(!challenge_of(&r).contains("error"), "{what}");
            assert_eq!(r.json()["error"]["code"], "unauthenticated", "{what}");
        }
    }
}

#[tokio::test]
async fn a_token_that_was_read_and_refused_gets_the_invalid_token_challenge() {
    for mode in [TierMode::Off, TierMode::Required] {
        let h = up(Some(mode)).await;
        for (what, auth) in invalid_forms() {
            let r = send(&h, "POST", "/mcp", &mcp_post(&auth), Some(INITIALIZE)).await;
            assert_eq!(r.status, 401, "{what}: {r:?}");
            assert_eq!(challenge_of(&r), expected(mode, "invalid"), "{what}");
            assert_eq!(r.json()["error"]["code"], "unauthenticated", "{what}");
        }
    }
}

/// The body never tells a token that does not exist from one that was not sent: the two 401s have the same code, words
/// and flag, and differ in the header and nowhere else.
#[tokio::test]
async fn the_two_401s_have_one_body_and_differ_in_the_challenge_alone() {
    let h = up(Some(TierMode::Required)).await;
    let missing = send(&h, "POST", "/mcp", &mcp_post(&[]), Some(INITIALIZE)).await;
    let invalid = send(
        &h,
        "POST",
        "/mcp",
        &mcp_post(&[("authorization", "Bearer nope")]),
        Some(INITIALIZE),
    )
    .await;
    assert_eq!(
        (missing.status, &missing.body),
        (invalid.status, &invalid.body)
    );
    let strip = |r: &Raw| {
        r.headers
            .iter()
            .filter(|(n, _)| n != "www-authenticate" && n != "date")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(strip(&missing), strip(&invalid));
    assert_ne!(challenge_of(&missing), challenge_of(&invalid));
    assert_eq!(
        golden("mcp-401-missing-required.txt", &missing.dump()),
        missing.dump()
    );
    assert_eq!(
        golden("mcp-401-invalid-required.txt", &invalid.dump()),
        invalid.dump()
    );
}

#[tokio::test]
async fn the_header_grammar_is_one_challenge_of_the_bearer_scheme_with_quoted_values() {
    for mode in [TierMode::Off, TierMode::Required] {
        let h = up(Some(mode)).await;
        for auth in [vec![], vec![("authorization", "Bearer nope")]] {
            let r = send(&h, "POST", "/mcp", &mcp_post(&auth), Some(INITIALIZE)).await;
            assert_eq!(r.all("www-authenticate").len(), 1, "one header line: {r:?}");
            let text = challenge_of(&r);
            // `Bearer` and one space, then comma separated `name="value"` pairs, each value quoted, nothing quoted
            // with a character that needs an escape, no control character, no pair repeated, no token68.
            let params = text
                .strip_prefix("Bearer ")
                .expect("the scheme and a space");
            let mut names = Vec::new();
            let mut rest = params;
            while !rest.is_empty() {
                let (name, after) = rest.split_once("=\"").expect("a pair is name=\"value\"");
                assert!(
                    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                    "{name}"
                );
                let (value, after) = after.split_once('"').expect("the value is closed");
                assert!(!value.contains('\\'), "no escape is needed: {value}");
                assert!(value.bytes().all(|b| (0x20..0x7f).contains(&b)), "{value}");
                names.push(name.to_owned());
                rest = after.strip_prefix(", ").unwrap_or(after);
            }
            let mut sorted = names.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), names.len(), "a name is repeated: {names:?}");
            let allowed = ["error", "error_description", "resource_metadata", "scope"];
            assert!(
                names.iter().all(|n| allowed.contains(&n.as_str())),
                "{names:?}"
            );
            // The order a client reads them in: error first, the address of the document, the scope last.
            let at = |n: &str| names.iter().position(|x| x == n);
            assert!(at("resource_metadata").is_some());
            assert_eq!(at("scope").is_some(), mode == TierMode::Required);
            if let (Some(e), Some(d)) = (at("error"), at("error_description")) {
                assert!(e < d);
            }
            assert!(text.is_ascii() && !text.contains('\n') && !text.contains('\r'));
        }
    }
}

#[tokio::test]
async fn every_method_of_mcp_gets_the_challenge_and_a_good_token_gets_none() {
    let h = up(Some(TierMode::Required)).await;
    for method in ["POST", "GET", "DELETE"] {
        let body = (method == "POST").then_some(INITIALIZE);
        let r = send(&h, method, "/mcp", &mcp_post(&[]), body).await;
        assert_eq!(r.status, 401, "{method}: {r:?}");
        assert_eq!(
            challenge_of(&r),
            expected(TierMode::Required, "missing"),
            "{method}"
        );
    }
    for who in [&ALL, &BEA] {
        let token = format!("Bearer {}", who.token);
        let r = send(
            &h,
            "POST",
            "/mcp",
            &mcp_post(&[("authorization", token.as_str())]),
            Some(INITIALIZE),
        )
        .await;
        assert_ne!(r.status, 401, "{}: {r:?}", who.name);
        assert!(r.all("www-authenticate").is_empty(), "{}: {r:?}", who.name);
    }
}

/// The address in a challenge is the configured one and nothing a request says can move it.
#[tokio::test]
async fn a_hostile_host_or_forwarded_header_cannot_move_the_address_in_the_challenge() {
    let h = up(Some(TierMode::Required)).await;
    let sets: [&[(&str, &str)]; 7] = [
        &[("x-forwarded-host", "evil.example")],
        &[("x-forwarded-proto", "http"), ("x-forwarded-port", "9")],
        &[("x-forwarded-prefix", "/evil"), ("x-original-url", "/evil")],
        &[("forwarded", "host=evil.example;proto=http")],
        &[
            ("origin", "https://evil.example"),
            ("referer", "https://evil.example/"),
        ],
        &[("x-real-ip", "6.6.6.6"), ("x-forwarded-for", "6.6.6.6")],
        &[("host", "evil.example")],
    ];
    for kind_has_token in [false, true] {
        let base: Vec<(&str, &str)> = if kind_has_token {
            vec![("authorization", "Bearer nope")]
        } else {
            vec![]
        };
        let baseline = send(&h, "POST", "/mcp", &mcp_post(&base), Some(INITIALIZE)).await;
        for set in sets {
            let mut headers = mcp_post(&base);
            headers.extend_from_slice(set);
            let r = send(&h, "POST", "/mcp", &headers, Some(INITIALIZE)).await;
            // The host check of the MCP route may answer first for a host it does not know; a 401 of the gate comes
            // before it, and its challenge is the same bytes.
            assert_eq!(r.status, baseline.status, "{set:?}: {r:?}");
            assert_eq!(challenge_of(&r), challenge_of(&baseline), "{set:?}");
            assert!(!format!("{r:?}").contains("evil"), "{set:?}: {r:?}");
        }
    }
}

/// A refusal that is not a missing or wrong credential is not a challenge: a challenge sends a client to sign in, and
/// signing in does not help against a rate limit or a failing identity provider.
#[tokio::test]
async fn a_refusal_that_is_not_about_the_credential_carries_no_challenge() {
    struct Down;
    impl Authenticator for Down {
        fn authenticate<'a>(&'a self, _: Credential<'a>) -> AuthFuture<'a> {
            Box::pin(std::future::ready(Err(AuthError::Unavailable(
                "the provider at 10.0.0.7 is down".into(),
            ))))
        }
    }
    let h = world_with(Wiring {
        protected: Some(protected(TierMode::Required)),
        auth: Some(Arc::new(Down)),
        ..Wiring::default()
    })
    .await;
    let r = send(
        &h,
        "POST",
        "/mcp",
        &mcp_post(&[("authorization", "Bearer agent-token-all-0001")]),
        Some(INITIALIZE),
    )
    .await;
    assert_eq!(r.status, 503, "{r:?}");
    assert!(r.all("www-authenticate").is_empty(), "{r:?}");
    assert_eq!(r.json()["error"]["code"], "unavailable");
    assert!(!r.body.contains("10.0.0.7"));
    // With no credential at all the provider is not asked, and the answer is the challenge as before.
    let r = send(&h, "POST", "/mcp", &mcp_post(&[]), Some(INITIALIZE)).await;
    assert_eq!(r.status, 401);
    assert_eq!(challenge_of(&r), expected(TierMode::Required, "missing"));

    let limited = world_with(Wiring {
        protected: Some(protected(TierMode::Required)),
        config: Some(meldframe_http::Config {
            per_client: meldframe_http::Rate {
                burst: 2,
                per_second: 1,
            },
            ..mcp_common::config()
        }),
        ..Wiring::default()
    })
    .await;
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(send(&limited, "POST", "/mcp", &mcp_post(&[]), Some(INITIALIZE)).await);
    }
    let refused = seen
        .iter()
        .find(|r| r.status == 429)
        .expect("the budget ran out");
    assert!(refused.all("www-authenticate").is_empty(), "{refused:?}");
    assert_eq!(refused.json()["error"]["code"], "rate_limited");
}

/// A real client is refused by the real server with the challenge in its answer. What this client makes of the header
/// is its own (it may follow the address or only fail); the test asks that it does not connect and that nothing of
/// the secret it sent comes back in what it reports.
#[tokio::test]
async fn a_real_mcp_client_without_a_good_token_does_not_connect() {
    let h = up(Some(TierMode::Required)).await;
    for token in [None, Some("not-a-token"), Some("")] {
        let err = match try_connect(&h, token).await {
            Ok(_) => panic!("{token:?} connected"),
            Err(e) => e,
        };
        assert!(!err.is_empty());
        for secret in [
            "not-a-token",
            "agent-token-all-0001",
            "person-token-bea-0001",
        ] {
            assert!(!err.contains(secret), "{token:?}: {err}");
        }
    }
    assert!(try_connect(&h, Some(ALL.token)).await.is_ok());
    assert!(try_connect(&h, Some(BEA.token)).await.is_ok());
}

/// A server with no protected resource configured keeps the bare scheme it always sent: nothing in the 401 changes
/// for a deployment that has not set the public origin.
#[tokio::test]
async fn a_server_with_no_resource_keeps_the_bare_challenge_in_every_form() {
    let h = up(None).await;
    for (what, auth) in missing_forms().into_iter().chain(invalid_forms()) {
        let r = send(&h, "POST", "/mcp", &mcp_post(&auth), Some(INITIALIZE)).await;
        assert_eq!(r.status, 401, "{what}");
        assert_eq!(r.header("www-authenticate"), Some("Bearer"), "{what}");
    }
}
