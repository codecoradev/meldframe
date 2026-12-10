//! CORS for a browser-based MCP client (`Origin: https://claude.ai` and the like), which is off unless the operator lists
//! origins: `/mcp` and the protected-resource metadata answer a preflight and expose `WWW-Authenticate` and
//! `Mcp-Session-Id` to a listed origin only, and an unlisted one gets what it got before (no header). The credential is a
//! bearer header and never a cookie, so a listed origin gains nothing beyond what the token gives.

#[path = "mcp_common/mod.rs"]
mod common;
use axum::Router;
use common::*;
use meldframe_http::mcp::McpCors;
use std::net::SocketAddr;

const CLAUDE: &str = "https://claude.ai";

/// The harness's real MCP router behind the CORS layer, as `main.rs` puts it, on a socket of its own.
async fn behind_cors(origins: &str) -> SocketAddr {
    let h = start().await;
    let target = h.addr;
    let cors = McpCors::parse(origins).unwrap().expect("origins listed");
    // A thin reverse of the harness: the layer sits in front of a router that forwards to the harness's server.
    let app: Router = cors.layer(Router::new().fallback(
        move |req: axum::extract::Request| async move {
            let (parts, body) = req.into_parts();
            let url = format!("http://{target}{}", parts.uri);
            let mut out = reqwest::Client::new().request(parts.method, url);
            for (name, value) in &parts.headers {
                if name != "host" {
                    out = out.header(name, value);
                }
            }
            let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap();
            let reply = out.body(bytes).send().await.unwrap();
            let mut builder = axum::response::Response::builder().status(reply.status());
            for (name, value) in reply.headers() {
                builder = builder.header(name, value);
            }
            builder
                .body(axum::body::Body::from(reply.bytes().await.unwrap()))
                .unwrap()
        },
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    std::mem::forget(h);
    addr
}

async fn preflight(addr: SocketAddr, path: &str, origin: &str) -> reqwest::Response {
    reqwest::Client::new()
        .request(reqwest::Method::OPTIONS, format!("http://{addr}{path}"))
        .header("origin", origin)
        .header("access-control-request-method", "POST")
        .header(
            "access-control-request-headers",
            "authorization,content-type,mcp-protocol-version,mcp-method",
        )
        .send()
        .await
        .unwrap()
}

fn header<'a>(r: &'a reqwest::Response, name: &str) -> Option<&'a str> {
    r.headers().get(name).and_then(|v| v.to_str().ok())
}

#[tokio::test]
async fn a_listed_origin_gets_a_preflight_with_no_credential_and_the_headers_the_modern_revision_sends()
 {
    let addr = behind_cors(CLAUDE).await;
    for path in ["/mcp", "/.well-known/oauth-protected-resource/mcp"] {
        let r = preflight(addr, path, CLAUDE).await;
        assert_eq!(r.status().as_u16(), 204, "{path}");
        assert_eq!(header(&r, "access-control-allow-origin"), Some(CLAUDE));
        let allowed = header(&r, "access-control-allow-headers")
            .unwrap()
            .to_ascii_lowercase();
        for want in [
            "authorization",
            "content-type",
            "mcp-protocol-version",
            "mcp-session-id",
            "mcp-method",
            "mcp-name",
        ] {
            assert!(allowed.contains(want), "{want} in {allowed}");
        }
        assert!(
            header(&r, "access-control-allow-methods")
                .unwrap()
                .contains("POST")
        );
        assert_eq!(
            header(&r, "access-control-allow-credentials"),
            None,
            "a bearer header, never a cookie"
        );
        assert!(
            header(&r, "vary")
                .unwrap()
                .to_ascii_lowercase()
                .contains("origin")
        );
    }
}

#[tokio::test]
async fn an_answer_to_a_listed_origin_exposes_the_challenge_and_the_session_id() {
    let addr = behind_cors(CLAUDE).await;
    let r = reqwest::Client::new()
        .post(format!("http://{addr}/mcp"))
        .header("origin", CLAUDE)
        .json(&serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 401, "the gate still answers");
    assert_eq!(header(&r, "access-control-allow-origin"), Some(CLAUDE));
    let exposed = header(&r, "access-control-expose-headers")
        .unwrap()
        .to_ascii_lowercase();
    assert!(
        exposed.contains("www-authenticate") && exposed.contains("mcp-session-id"),
        "{exposed}"
    );
}

#[tokio::test]
async fn an_origin_that_is_not_listed_gets_no_cors_header_and_no_preflight() {
    let addr = behind_cors(CLAUDE).await;
    for origin in [
        "https://evil.example",
        "https://claude.ai.evil.example",
        "http://claude.ai",
        "null",
    ] {
        let r = preflight(addr, "/mcp", origin).await;
        assert_ne!(r.status().as_u16(), 204, "{origin}");
        assert!(
            r.headers()
                .keys()
                .all(|k| !k.as_str().starts_with("access-control-")),
            "{origin}"
        );
        let post = reqwest::Client::new()
            .post(format!("http://{addr}/mcp"))
            .header("origin", origin)
            .send()
            .await
            .unwrap();
        assert!(
            post.headers()
                .keys()
                .all(|k| !k.as_str().starts_with("access-control-")),
            "{origin}"
        );
    }
    // No `Origin` at all (a server-side client, as Claude's own backend is): nothing is added.
    let r = reqwest::Client::new()
        .post(format!("http://{addr}/mcp"))
        .send()
        .await
        .unwrap();
    assert!(
        r.headers()
            .keys()
            .all(|k| !k.as_str().starts_with("access-control-"))
    );
}

#[tokio::test]
async fn other_paths_never_get_cors_even_for_a_listed_origin() {
    let addr = behind_cors(CLAUDE).await;
    for path in ["/v1/health", "/v1/session", "/v1/files/f"] {
        let r = preflight(addr, path, CLAUDE).await;
        assert!(
            r.headers()
                .keys()
                .all(|k| !k.as_str().starts_with("access-control-")),
            "{path}"
        );
    }
}

/// Every `Vary` value of an answer, lower-cased, split at commas.
fn vary(r: &reqwest::Response) -> Vec<String> {
    r.headers()
        .get_all("vary")
        .iter()
        .flat_map(|v| v.to_str().unwrap().split(','))
        .map(|v| v.trim().to_ascii_lowercase())
        .collect()
}

#[tokio::test]
async fn every_answer_for_a_covered_path_varies_on_origin_listed_or_not() {
    // The protected-resource documents are `Cache-Control: public, max-age=300`: a shared cache that stored the answer
    // for one origin (or for none) must not serve it to another, so `Vary: Origin` is on every answer of a covered path.
    let addr = behind_cors(CLAUDE).await;
    for path in [
        "/mcp",
        "/.well-known/oauth-protected-resource",
        "/.well-known/oauth-protected-resource/mcp",
    ] {
        let client = reqwest::Client::new();
        let url = format!("http://{addr}{path}");
        let listed = client.get(&url).header("origin", CLAUDE).send().await;
        let unlisted = client
            .get(&url)
            .header("origin", "https://evil.example")
            .send()
            .await;
        let none = client.get(&url).send().await;
        let preflight_other = preflight(addr, path, "https://evil.example").await;
        let preflight_listed = preflight(addr, path, CLAUDE).await;
        for (what, r) in [
            ("listed", listed.unwrap()),
            ("unlisted", unlisted.unwrap()),
            ("no origin", none.unwrap()),
            ("preflight from an unlisted origin", preflight_other),
            ("preflight from a listed origin", preflight_listed),
        ] {
            let all = vary(&r);
            assert_eq!(
                all.iter().filter(|v| *v == "origin").count(),
                1,
                "{path} {what}: {all:?}"
            );
        }
    }
    // A path the layer is not for gets nothing from it.
    let r = reqwest::Client::new()
        .get(format!("http://{addr}/v1/health"))
        .header("origin", CLAUDE)
        .send()
        .await
        .unwrap();
    assert!(!vary(&r).iter().any(|v| v == "origin"));
}

#[test]
fn an_entry_with_the_default_port_can_never_match_a_browser_and_is_refused() {
    // A browser writes `https://claude.ai`, never `https://claude.ai:443`, so such an entry would list nothing.
    for bad in [
        "https://claude.ai:443",
        "http://localhost:80",
        "http://127.0.0.1:80",
    ] {
        let error = McpCors::parse(bad).unwrap_err();
        assert!(
            error.contains("default port") && error.contains(bad),
            "{bad}: {error}"
        );
    }
    // The other scheme's default port is an ordinary port.
    assert!(McpCors::parse("https://claude.ai:80").unwrap().is_some());
    assert!(McpCors::parse("http://localhost:443").unwrap().is_some());
}

#[test]
fn the_list_is_exact_origins_and_nothing_else() {
    assert!(McpCors::parse("").unwrap().is_none());
    assert!(McpCors::parse(" , ").unwrap().is_none());
    assert!(
        McpCors::parse("https://claude.ai, https://claude.com")
            .unwrap()
            .is_some()
    );
    assert!(
        McpCors::parse("http://localhost:6274,http://127.0.0.1:6274")
            .unwrap()
            .is_some()
    );
    for bad in [
        "*",
        "https://*.claude.ai",
        "https://claude.ai/",
        "https://claude.ai/path",
        "claude.ai",
        "http://claude.ai",
        "https://user@claude.ai",
        "https://Claude.AI",
        "https://claude",
        "https://203.0.113.7",
        "ftp://claude.ai",
        "https://claude.ai:0",
        "https://claude.ai:99999",
        "https://cla ude.ai",
        "null",
    ] {
        assert!(McpCors::parse(bad).is_err(), "{bad:?}");
    }
    let many = (0..17)
        .map(|i| format!("https://a{i}.example"))
        .collect::<Vec<_>>()
        .join(",");
    assert!(McpCors::parse(&many).is_err(), "more than 16");
}
