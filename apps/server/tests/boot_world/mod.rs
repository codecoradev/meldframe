//! The world of the tests that run the real binary against the fake identity provider: the provider, the server on a port
//! the test chose, and a browser by hand (requests with a cookie and an `Origin`, the sign-in walked step by step).
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use super::server_process::{Running, free_port, start_at};
use meldframe_fake_idp::{Client, FakeIdp, Settings as FakeSettings};
use reqwest::{Client as Http, Method, Response, redirect::Policy};
use serde_json::Value;

pub const WEB: &str = "meldframe-web";
pub const SECRET: &str = "test-secret-0123456789abcdef";
pub const AGENT: &str = "agent_client";
/// What Gatehouse issues (owner decision of 9 Dec 2026): the four provider scopes and no tier word. The tiers of an agent
/// are the cap its person sets on the Connected agents screen, not words in the token.
pub const GATEHOUSE: &[&str] = &["openid", "profile", "email", "offline_access"];
pub const ALL: &[&str] = &[
    "offline_access",
    "meldframe:read",
    "meldframe:change",
    "meldframe:delete",
];

pub struct Up {
    pub run: Running,
    pub idp: FakeIdp,
    pub origin: String,
    vars: Vec<(String, String)>,
    dev: bool,
}

pub async fn up(extra: &[(&str, &str)], dev: bool) -> Up {
    let port = free_port();
    let origin = format!("http://127.0.0.1:{port}");
    let settings = FakeSettings::new(vec![
        Client::confidential(WEB, SECRET)
            .redirect(&format!("{origin}/v1/auth/callback"))
            .backchannel_logout(&format!("{origin}/v1/auth/backchannel-logout")),
        Client::public(AGENT).redirect("http://127.0.0.1:33418/callback"),
    ]);
    let idp = FakeIdp::start(settings).await.expect("the fake starts");
    let issuer = idp.issuer().to_owned();
    let mut vars = vec![
        ("MELDFRAME_PUBLIC_ORIGIN", origin.as_str()),
        ("MELDFRAME_OIDC_ISSUER", issuer.as_str()),
        ("MELDFRAME_OIDC_CLIENT_ID", WEB),
        ("MELDFRAME_OIDC_CLIENT_SECRET", SECRET),
        ("MELDFRAME_SIGNUP", "open"),
    ];
    vars.extend_from_slice(extra);
    let run = start_at(port, &vars, dev);
    let vars = vars
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    Up {
        run,
        idp,
        origin,
        vars,
        dev,
    }
}

pub fn http() -> Http {
    Http::builder().redirect(Policy::none()).build().unwrap()
}

pub fn cookie_of(r: &Response, name: &str) -> Option<String> {
    r.headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|line| {
            let first = line.split(';').next()?;
            let (n, v) = first.split_once('=')?;
            (n == name && !v.is_empty()).then(|| format!("{n}={v}"))
        })
}

pub fn location(r: &Response) -> String {
    r.headers()["location"].to_str().unwrap().to_owned()
}

impl Up {
    /// Stops the server and starts it again on the same port with the same environment: what lives in the database stays.
    pub fn restart(&mut self) {
        self.run.stop();
        let vars: Vec<(&str, &str)> = self
            .vars
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        self.run = start_at(self.run.port, &vars, self.dev);
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// A request as the page, with the cookie and an `Origin` of the page's own.
    pub async fn page(
        &self,
        method: &str,
        path: &str,
        cookie: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let mut req = http()
            .request(
                Method::from_bytes(method.as_bytes()).unwrap(),
                self.url(path),
            )
            .header("cookie", cookie)
            .header("origin", &self.origin);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let r = req.send().await.unwrap();
        let status = r.status().as_u16();
        (status, r.json().await.unwrap_or(Value::Null))
    }

    /// The whole sign-in as a browser does it, by hand: login, the provider, the callback. The session cookie.
    pub async fn sign_in(&self) -> String {
        let login = http().get(self.url("/v1/auth/login")).send().await.unwrap();
        assert_eq!(login.status(), 303, "{:?}", login.headers());
        let attempt = cookie_of(&login, "mf_login").expect("the login cookie");
        let provider = http().get(location(&login)).send().await.unwrap();
        assert_eq!(provider.status(), 302);
        let back = http()
            .get(location(&provider))
            .header("cookie", &attempt)
            .send()
            .await
            .unwrap();
        assert_eq!(back.status(), 303);
        assert_eq!(location(&back), "/", "the callback says no error");
        cookie_of(&back, "mf_sid").expect("the session cookie")
    }

    pub fn token(&self) -> String {
        self.token_of("gh_person_1", ALL)
    }

    /// The access token the client `AGENT` holds for `sub` with the scope words `scope`.
    pub fn token_of(&self, sub: &str, scope: &[&str]) -> String {
        self.idp
            .control()
            .access_token(AGENT, sub, scope, &self.url("/mcp"))
    }

    /// An `initialize` call to `/mcp` with the bearer token `token` (none: no credential), as the first request of any MCP
    /// client: the answer is the one a client reads to learn what to do next.
    pub async fn initialize(&self, token: Option<&str>) -> Response {
        let mut req = http()
            .post(self.url("/mcp"))
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}"#);
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        req.send().await.unwrap()
    }
}
