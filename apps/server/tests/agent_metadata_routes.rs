//! ADR-0022, slice 15b: the protected resource routes. The whole server as `main.rs` wires it, on a real socket: the
//! metadata document of RFC 9728 at its two addresses, its headers, its methods, what is not an address of it, and what a
//! request can and cannot change about it.

mod agent_world;
mod mcp_common;
mod principal_world;

use crate::mcp_common::Harness;
use agent_world::*;
use meldframe_http::Rate;
use meldframe_http_agents::TierMode;
use principal_world::{Wiring, world_with};

const DOC_OFF: &str = include_str!(
    "../../../crates/integrations/meldframe-http-agents/tests/golden/document-off.json"
);
const DOC_REQUIRED: &str = include_str!(
    "../../../crates/integrations/meldframe-http-agents/tests/golden/document-required.json"
);

/// Headers a public document must never carry: a cookie, a CORS grant, a credential challenge, a framing or
/// reflection of the request.
const NEVER: [&str; 9] = [
    "set-cookie",
    "access-control-allow-origin",
    "access-control-allow-credentials",
    "access-control-allow-methods",
    "access-control-allow-headers",
    "access-control-expose-headers",
    "www-authenticate",
    "location",
    "vary",
];

fn assert_plain(r: &Raw, what: &str) {
    for name in NEVER {
        assert!(r.all(name).is_empty(), "{what}: {name}: {r:?}");
    }
}

/// What a path that is not an address of the document answers. The server refuses a path no route has as it always did:
/// with no credential a 401 whose challenge is the bare scheme (the gate of `/mcp` is the fallback of the whole server),
/// with a good token a 404. The metadata challenge is for `/mcp` and never goes to another path.
async fn assert_not_the_document(h: &Harness, path: &str) {
    let anon = get(h, path, &[]).await;
    assert_eq!(anon.status, 401, "{path}: {anon:?}");
    assert_eq!(anon.header("www-authenticate"), Some("Bearer"), "{path}");
    assert!(!anon.body.contains("authorization_servers"), "{path}");
    let token = format!("Bearer {}", principal_world::ALL.token);
    let authed = get(h, path, &[("authorization", token.as_str())]).await;
    assert_eq!(authed.status, 404, "{path}: {authed:?}");
    assert!(!authed.body.contains("authorization_servers"), "{path}");
    assert!(authed.all("www-authenticate").is_empty(), "{path}");
}

#[tokio::test]
async fn both_addresses_serve_the_golden_document_in_both_modes() {
    for (mode, doc, name) in [
        (TierMode::Off, DOC_OFF, "document-get-off.txt"),
        (
            TierMode::Required,
            DOC_REQUIRED,
            "document-get-required.txt",
        ),
    ] {
        let h = up(Some(mode)).await;
        let mut seen = Vec::new();
        for path in PATHS {
            let r = get(&h, path, &[]).await;
            assert_eq!(r.status, 200, "{path}: {r:?}");
            assert_eq!(r.body, doc, "{path}");
            assert_eq!(golden(name, &r.dump()), r.dump(), "{path}");
            assert_plain(&r, path);
            seen.push(r.dump());
        }
        assert_eq!(seen[0], seen[1], "the two forms are one answer");
    }
}

#[tokio::test]
async fn the_headers_are_exactly_these() {
    let h = up(Some(TierMode::Off)).await;
    let r = get(&h, PATHS[0], &[]).await;
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.header("cache-control"), Some("public, max-age=300"));
    assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        r.header("content-length")
            .map(|l| l.parse::<usize>().unwrap()),
        Some(DOC_OFF.len())
    );
    let mut names: Vec<&str> = r.headers.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "cache-control",
            "content-length",
            "content-type",
            "date",
            "x-content-type-options"
        ],
        "a new header is a decision, so it is listed here"
    );
    assert!(r.header("etag").is_none() && r.header("last-modified").is_none());
}

#[tokio::test]
async fn the_document_names_the_resource_that_the_challenge_and_the_mcp_route_stand_for() {
    let h = up(Some(TierMode::Required)).await;
    let doc = get(&h, PATHS[0], &[]).await.json();
    let resource = doc["resource"].as_str().unwrap();
    assert_eq!(resource, format!("{ORIGIN}/mcp"));
    // The `/mcp` of that identifier is a route of this server (a call with no token is a 401, not a 404) ...
    let path = resource.strip_prefix(ORIGIN).unwrap();
    let r = send(&h, "POST", path, &mcp_post(&[]), Some(INITIALIZE)).await;
    assert_eq!(r.status, 401, "{r:?}");
    // ... whose challenge names an address that is, on this server, one of the two forms.
    let url = r
        .header("www-authenticate")
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap()
        .split(", ")
        .find_map(|p| p.strip_prefix("resource_metadata=\""))
        .and_then(|p| p.strip_suffix('"'))
        .unwrap()
        .to_owned();
    assert_eq!(url, METADATA_URL);
    let served = get(&h, url.strip_prefix(ORIGIN).unwrap(), &[]).await;
    assert_eq!(served.status, 200);
    assert_eq!(served.body, DOC_REQUIRED);
    assert_eq!(doc["authorization_servers"], serde_json::json!([ISSUER]));
}

#[tokio::test]
async fn a_head_is_a_get_without_a_body() {
    let h = up(Some(TierMode::Off)).await;
    for path in PATHS {
        let get = get(&h, path, &[]).await;
        let head = send(&h, "HEAD", path, &[], None).await;
        assert_eq!(head.status, 200, "{path}");
        assert_eq!(head.body, "", "{path}");
        let strip = |r: &Raw| {
            let mut v: Vec<_> = r
                .headers
                .iter()
                .filter(|(n, _)| n != "date")
                .cloned()
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            strip(&head),
            strip(&get),
            "{path}: a HEAD says what a GET would"
        );
        assert_eq!(golden("document-head.txt", &head.dump()), head.dump());
    }
}

#[tokio::test]
async fn every_other_method_is_405_and_allows_get_and_head_only() {
    let h = up(Some(TierMode::Required)).await;
    for path in PATHS {
        for method in ["POST", "PUT", "PATCH", "DELETE", "OPTIONS", "TRACE"] {
            let body =
                (method != "OPTIONS" && method != "TRACE" && method != "DELETE").then_some("{}");
            let r = send(
                &h,
                method,
                path,
                &[("content-type", "application/json")],
                body,
            )
            .await;
            assert_eq!(r.status, 405, "{method} {path}: {r:?}");
            assert_eq!(r.header("allow"), Some("GET,HEAD"), "{method} {path}");
            assert_eq!(r.body, "", "{method} {path}");
            assert_plain(&r, &format!("{method} {path}"));
        }
    }
    let options = send(&h, "OPTIONS", PATHS[0], &[], None).await;
    assert_eq!(
        golden("document-options.txt", &options.dump()),
        options.dump()
    );
}

/// ADR-0022: no CORS on `/mcp` by default, because Claude Code is not a browser. The same is chosen for the metadata
/// (the ADR is silent on it): no `Access-Control-*` header is ever sent, so a page of another origin cannot read it, and
/// a preflight is refused.
#[tokio::test]
async fn no_cors_header_is_sent_for_any_origin_or_preflight() {
    let h = up(Some(TierMode::Off)).await;
    for path in PATHS {
        for origin in ["https://evil.example", ORIGIN, "null", "http://127.0.0.1:1"] {
            let get = get(&h, path, &[("origin", origin)]).await;
            assert_eq!(get.status, 200);
            assert_plain(&get, &format!("GET {path} from {origin}"));
            let preflight = send(
                &h,
                "OPTIONS",
                path,
                &[
                    ("origin", origin),
                    ("access-control-request-method", "GET"),
                    ("access-control-request-headers", "authorization"),
                ],
                None,
            )
            .await;
            assert_eq!(preflight.status, 405, "{path} from {origin}");
            assert_plain(&preflight, &format!("preflight {path} from {origin}"));
        }
    }
}

/// The document is built from the configuration alone: a request that claims another host, scheme, port or prefix gets
/// the same bytes, and nothing of what it said comes back.
#[tokio::test]
async fn a_hostile_host_or_forwarded_header_changes_nothing() {
    let h = up(Some(TierMode::Required)).await;
    let sets: [&[(&str, &str)]; 10] = [
        &[("host", "evil.example")],
        &[("host", "evil.example:8443")],
        &[("host", "meldframe.example@evil.example")],
        &[("x-forwarded-host", "evil.example")],
        &[("x-forwarded-proto", "http"), ("x-forwarded-port", "1")],
        &[("x-forwarded-prefix", "/evil"), ("x-original-url", "/evil")],
        &[("forwarded", "for=1.2.3.4;host=evil.example;proto=http")],
        &[("x-forwarded-for", "6.6.6.6"), ("x-real-ip", "6.6.6.6")],
        &[
            ("origin", "https://evil.example"),
            ("referer", "https://evil.example/x"),
        ],
        &[
            ("host", "evil.example"),
            ("x-forwarded-host", "evil.example"),
            ("forwarded", "host=evil.example"),
            ("origin", "https://evil.example"),
        ],
    ];
    for path in PATHS {
        let baseline = get(&h, path, &[]).await;
        for set in sets {
            let r = get(&h, path, set).await;
            assert_eq!(r.dump(), baseline.dump(), "{path} with {set:?}");
            let everything = format!("{r:?}");
            assert!(
                !everything.contains("evil"),
                "{path} with {set:?}: {everything}"
            );
        }
    }
}

#[tokio::test]
async fn the_document_is_public_and_a_credential_or_a_cookie_changes_nothing() {
    let h = up(Some(TierMode::Off)).await;
    let baseline = get(&h, PATHS[0], &[]).await.dump();
    let sets: [&[(&str, &str)]; 6] = [
        &[("authorization", "Bearer agent-token-all-0001")],
        &[("authorization", "Bearer person-token-bea-0001")],
        &[("authorization", "Bearer not-a-token")],
        &[("authorization", "Basic dXNlcjpwdw==")],
        &[("authorization", "")],
        &[("cookie", "__Host-mf_sid=abc; mf_sid=abc")],
    ];
    for set in sets {
        for path in PATHS {
            let r = get(&h, path, set).await;
            assert_eq!(r.dump(), baseline, "{path} with {set:?}");
        }
    }
    // Two answers a moment apart are the same bytes.
    assert_eq!(get(&h, PATHS[1], &[]).await.dump(), baseline);
}

#[tokio::test]
async fn a_query_string_is_ignored_and_a_fragment_cannot_be_sent() {
    let h = up(Some(TierMode::Off)).await;
    let baseline = get(&h, PATHS[0], &[]).await.dump();
    for q in [
        "?x=1",
        "?",
        "?resource=https://evil.example/mcp",
        "?a=b&a=c",
    ] {
        let r = get(&h, &format!("{}{q}", PATHS[0]), &[]).await;
        assert_eq!(r.dump(), baseline, "{q}");
    }
}

#[tokio::test]
async fn only_the_two_forms_are_addresses_of_the_document() {
    let h = up(Some(TierMode::Required)).await;
    for path in [
        "/.well-known/oauth-protected-resource/mcp/",
        "/.well-known/oauth-protected-resource/",
        "/.well-known/oauth-protected-resource/mcp/extra",
        "/.well-known/oauth-protected-resource/MCP",
        "/.well-known/OAuth-Protected-Resource/mcp",
        "/.well-known/oauth-protected-resource/other",
        "/.well-known/oauth-protected-resource/v1/mcp",
        "/.well-known/oauth-protected-resourc",
        "/.well-known/oauth-protected-resource.json",
        "/.well-known/oauth-authorization-server",
        "/.well-known/openid-configuration",
        "/.well-known/oauth-authorization-server/mcp",
        "/oauth-protected-resource",
        "//.well-known/oauth-protected-resource/mcp",
    ] {
        assert_not_the_document(&h, path).await;
    }
    // A path under `/mcp` belongs to the endpoint, so it is refused as the endpoint is, with its challenge.
    let r = get(&h, "/mcp/.well-known/oauth-protected-resource", &[]).await;
    assert_eq!(r.status, 401);
    assert!(
        r.header("www-authenticate")
            .unwrap()
            .contains("resource_metadata=")
    );
    assert!(!r.body.contains("authorization_servers"));
}

#[tokio::test]
async fn the_address_budget_covers_the_document_and_a_refusal_is_not_a_challenge() {
    let config = meldframe_http::Config {
        per_client: Rate {
            burst: 3,
            per_second: 1,
        },
        ..mcp_common::config()
    };
    let h = world_with(Wiring {
        protected: Some(protected(TierMode::Off)),
        config: Some(config),
        ..Wiring::default()
    })
    .await;
    for i in 0..3 {
        assert_eq!(get(&h, PATHS[i % 2], &[]).await.status, 200, "call {i}");
    }
    let refused = get(&h, PATHS[0], &[]).await;
    assert_eq!(refused.status, 429, "{refused:?}");
    assert_eq!(refused.json()["error"]["code"], "rate_limited");
    assert!(refused.header("retry-after").is_some());
    assert!(refused.all("www-authenticate").is_empty());
    assert!(!refused.body.contains("authorization_servers"));
}

/// A server with no public origin and no issuer set has no protected resource: no route of the document, and the
/// bare `Bearer` it always sent.
#[tokio::test]
async fn without_a_configuration_there_is_no_document_and_the_challenge_stays_bare() {
    let h = up(None).await;
    for path in PATHS {
        assert_not_the_document(&h, path).await;
    }
    let missing = send(&h, "POST", "/mcp", &mcp_post(&[]), Some(INITIALIZE)).await;
    assert_eq!(missing.status, 401);
    assert_eq!(missing.header("www-authenticate"), Some("Bearer"));
    let bad = send(
        &h,
        "POST",
        "/mcp",
        &mcp_post(&[("authorization", "Bearer nope")]),
        Some(INITIALIZE),
    )
    .await;
    assert_eq!(bad.status, 401);
    assert_eq!(bad.header("www-authenticate"), Some("Bearer"));
    assert_eq!(missing.body, bad.body);
}
