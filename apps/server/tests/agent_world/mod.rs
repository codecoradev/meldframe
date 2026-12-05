//! What the tests of ADR-0022 slice 15b share: the whole server as `main.rs` wires it (the world of slice 15a) with `/mcp` as
//! a protected resource, a raw HTTP client that keeps every header, and the golden files of the exchanges.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use crate::mcp_common::Harness;
use crate::principal_world::{Wiring, world_with};
use meldframe_http::PublicOrigin;
use meldframe_http_agents::{Protected, TierMode};
use serde_json::Value;

pub const ORIGIN: &str = "https://meldframe.example";
pub const ISSUER: &str = "https://gatehouse.example";
/// The address in every challenge, which a real client is sent to.
pub const METADATA_URL: &str = "https://meldframe.example/.well-known/oauth-protected-resource/mcp";
/// The two addresses the document is served at: the path-inserted form of RFC 9728 and the root form.
pub const PATHS: [&str; 2] = [
    "/.well-known/oauth-protected-resource/mcp",
    "/.well-known/oauth-protected-resource",
];

pub fn protected(mode: TierMode) -> Protected {
    Protected::new(&PublicOrigin::parse(ORIGIN).unwrap(), ISSUER, mode).unwrap()
}

/// The server with `/mcp` protected in `mode` (`None`: a server with no public origin set, so no resource).
pub async fn up(mode: Option<TierMode>) -> Harness {
    world_with(Wiring {
        protected: mode.map(protected),
        ..Wiring::default()
    })
    .await
}

/// What the real socket answered, with every header as it came.
#[derive(Debug)]
pub struct Raw {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Raw {
    /// The values of the header `name` (lower case), one for each line.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let mut all = self.all(name);
        assert!(all.len() <= 1, "{name} is repeated: {all:?}");
        all.pop()
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }

    /// A stable text of the answer: the status, the headers sorted and without the date, a blank line, the body.
    pub fn dump(&self) -> String {
        let mut lines: Vec<String> = self
            .headers
            .iter()
            .filter(|(n, _)| n != "date")
            .map(|(n, v)| format!("{n}: {v}"))
            .collect();
        lines.sort();
        format!("{}\n{}\n\n{}", self.status, lines.join("\n"), self.body)
    }
}

/// One request to the real socket. `headers` are sent as given, in order, a repeated name as repeated lines (so are
/// `Host` and `Authorization`); there is no redirect and no cookie jar.
pub async fn send(
    h: &Harness,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Raw {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
    let mut req = client.request(method, format!("http://{}{path}", h.addr));
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    if let Some(b) = body {
        req = req.body(b.to_owned());
    }
    let res = req.send().await.unwrap();
    let status = res.status().as_u16();
    let headers = res
        .headers()
        .iter()
        .map(|(n, v)| {
            (
                n.as_str().to_owned(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let body = res.text().await.unwrap();
    Raw {
        status,
        headers,
        body,
    }
}

pub async fn get(h: &Harness, path: &str, headers: &[(&str, &str)]) -> Raw {
    send(h, "GET", path, headers, None).await
}

/// The text of the golden file `name` of the exchanges (`tests/golden/agent/`), or, with `MELDFRAME_UPDATE_GOLDEN=1`,
/// writes `actual` there and returns it: the diff is then read like any other.
pub fn golden(name: &str, actual: &str) -> String {
    let path = format!("{}/tests/golden/agent/{name}", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return actual.to_owned();
    }
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e} (MELDFRAME_UPDATE_GOLDEN=1 writes it)"))
}

/// What a real MCP client (rmcp, over streamable HTTP) makes of connecting with `token`: `Ok` with the client, or the
/// text of the error it gives (`None`: no `Authorization` header at all).
pub async fn try_connect(
    h: &Harness,
    token: Option<&str>,
) -> Result<crate::mcp_common::Client, String> {
    use rmcp::{
        ClientServiceExt,
        model::ClientConfig,
        service::ClientLifecycleMode,
        transport::{
            StreamableHttpClientTransport,
            streamable_http_client::StreamableHttpClientTransportConfig,
        },
    };
    let mut config =
        StreamableHttpClientTransportConfig::with_uri(format!("http://{}/mcp", h.addr));
    if let Some(t) = token {
        config = config.auth_header(t);
    }
    ClientConfig::default()
        .serve_with_lifecycle(
            StreamableHttpClientTransport::from_config(config),
            ClientLifecycleMode::Auto {
                preferred_versions: vec![rmcp::model::ProtocolVersion::V_2026_07_28],
                legacy_version: Some(rmcp::model::ProtocolVersion::V_2025_11_25),
            },
        )
        .await
        .map_err(|e| format!("{e:?}"))
}

/// The one-line JSON-RPC request that opens an MCP exchange: what a client sends first.
pub const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}"#;

/// The headers of a POST that `/mcp` takes, with the credential line(s) `auth` added.
pub fn mcp_post<'a>(auth: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut h = vec![
        ("content-type", "application/json"),
        ("accept", "application/json, text/event-stream"),
    ];
    h.extend_from_slice(auth);
    h
}
