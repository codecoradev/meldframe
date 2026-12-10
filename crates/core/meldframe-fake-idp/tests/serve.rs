//! The real `meldframe-fake-idp-serve` binary as a child process: what it prints, what it registers for the server at the
//! origin it is told, what it refuses at start, and that a secret is never in its output. The provider's own behaviour is
//! `meldframe-fake-idp`'s tests; these hold the wiring a person relies on when they run it by hand.

use meldframe_fake_idp::request;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const SECRET: &str = "serve-test-secret-0123456789";
const LIMIT: Duration = Duration::from_secs(10);
/// RFC 7636, appendix B: a verifier and its S256 challenge.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

struct Serving {
    child: Child,
    issuer: String,
    /// Everything the process printed, to read for a secret.
    seen: std::sync::mpsc::Receiver<String>,
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn command(args: &[&str], secret: Option<&str>) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_meldframe-fake-idp-serve"));
    c.env_clear().args(args);
    if let Some(secret) = secret {
        c.env("MELDFRAME_FAKE_IDP_CLIENT_SECRET", secret);
    }
    c.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

fn serve(origin: &str) -> Serving {
    serve_with(origin, &[])
}

/// The provider with extra variables of the environment (the optional agent client).
fn serve_with(origin: &str, env: &[(&str, &str)]) -> Serving {
    let mut child = command(&["--origin", origin], Some(SECRET))
        .envs(env.iter().copied())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let issuer = line
        .trim()
        .strip_prefix("READY ")
        .unwrap_or_else(|| panic!("no READY line: {line:?}"))
        .to_owned();
    let (tx, seen) = std::sync::mpsc::channel();
    let _ = tx.send(line);
    std::thread::spawn(move || {
        for l in out.lines().map_while(Result::ok) {
            let _ = tx.send(l);
        }
    });
    Serving {
        child,
        issuer,
        seen,
    }
}

async fn get(url: &str) -> meldframe_fake_idp::Reply {
    request("GET", url, &[], b"", LIMIT).await.unwrap()
}

fn authorize(issuer: &str, redirect: &str) -> String {
    format!(
        "{issuer}/authorize?response_type=code&client_id=meldframe-web&redirect_uri={redirect}\
         &code_challenge={CHALLENGE}&code_challenge_method=S256&scope=openid&state=s1"
    )
}

#[tokio::test]
async fn it_prints_its_issuer_and_serves_discovery_on_loopback() {
    let s = serve("http://127.0.0.1:4999");
    assert!(s.issuer.starts_with("http://127.0.0.1:"), "{}", s.issuer);
    let doc = get(&format!("{}/.well-known/openid-configuration", s.issuer)).await;
    assert_eq!(doc.status, 200);
    assert_eq!(doc.json()["issuer"], s.issuer.as_str());
}

#[tokio::test]
async fn it_registers_the_callback_of_the_server_and_no_other_address() {
    let s = serve("http://127.0.0.1:4999");
    let ok = get(&authorize(
        &s.issuer,
        "http%3A%2F%2F127.0.0.1%3A4999%2Fv1%2Fauth%2Fcallback",
    ))
    .await;
    assert_eq!(ok.status, 302, "{}", ok.text());
    let to = ok.header("location").unwrap();
    assert!(
        to.starts_with("http://127.0.0.1:4999/v1/auth/callback?"),
        "{to}"
    );
    assert!(to.contains("code=") && to.contains("state=s1"), "{to}");
    for other in [
        "http%3A%2F%2F127.0.0.1%3A4998%2Fv1%2Fauth%2Fcallback",
        "http%3A%2F%2F127.0.0.1%3A4999%2Fother",
    ] {
        let bad = get(&authorize(&s.issuer, other)).await;
        assert_eq!(
            bad.status, 400,
            "{other}: a redirect to an unregistered address"
        );
    }
}

const AGENT: [(&str, &str); 2] = [
    ("MELDFRAME_FAKE_IDP_AGENT_CLIENT_ID", "meldframe-agent"),
    (
        "MELDFRAME_FAKE_IDP_AGENT_REDIRECT",
        "http://127.0.0.1:33418/callback",
    ),
];

/// An agent's authorize request: a public client, the code flow with PKCE, and the resource the access token is for.
fn agent_authorize(issuer: &str) -> String {
    format!(
        "{issuer}/authorize?response_type=code&client_id=meldframe-agent\
         &redirect_uri=http%3A%2F%2F127.0.0.1%3A33418%2Fcallback&code_challenge={CHALLENGE}\
         &code_challenge_method=S256&scope=offline_access&resource=http%3A%2F%2F127.0.0.1%3A4999%2Fmcp&state=a1"
    )
}

#[tokio::test]
async fn without_the_agent_variables_only_the_web_client_is_registered() {
    let s = serve("http://127.0.0.1:4999");
    assert_eq!(get(&agent_authorize(&s.issuer)).await.status, 400);
}

/// The code the agent's authorize request is answered with.
async fn agent_code(issuer: &str) -> String {
    let sent = get(&agent_authorize(issuer)).await;
    assert_eq!(sent.status, 302, "{}", sent.text());
    let to = sent.header("location").unwrap().to_owned();
    assert!(to.starts_with("http://127.0.0.1:33418/callback?"), "{to}");
    to.split("code=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_owned()
}

/// The agent's token request with the given PKCE verifier (none: the member is left out).
async fn agent_token(
    issuer: &str,
    code: &str,
    verifier: Option<&str>,
) -> meldframe_fake_idp::Reply {
    let verifier = verifier.map_or(String::new(), |v| format!("&code_verifier={v}"));
    let form = format!(
        "grant_type=authorization_code&code={code}{verifier}&client_id=meldframe-agent\
         &redirect_uri=http%3A%2F%2F127.0.0.1%3A33418%2Fcallback&resource=http%3A%2F%2F127.0.0.1%3A4999%2Fmcp"
    );
    request(
        "POST",
        &format!("{issuer}/token"),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        form.as_bytes(),
        LIMIT,
    )
    .await
    .unwrap()
}

/// The claims of a signed token (the payload only: the signature is `meldframe-oidc`'s to judge, not this test's).
fn claims(token: &str) -> serde_json::Value {
    use base64::Engine as _;
    let payload = token.split('.').nth(1).expect("a token has three parts");
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn the_agent_client_is_a_public_client_whose_access_token_is_for_the_resource() {
    let s = serve_with("http://127.0.0.1:4999", &AGENT);
    let code = agent_code(&s.issuer).await;
    let token = agent_token(&s.issuer, &code, Some(VERIFIER)).await;
    assert_eq!(token.status, 200, "{}", token.text());
    let body = token.json();
    assert_eq!(body["token_type"], "Bearer");
    let access = claims(body["access_token"].as_str().expect("an access token"));
    let audience = &access["aud"];
    let resource = "http://127.0.0.1:4999/mcp";
    assert!(
        audience == resource
            || audience
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == resource)),
        "the access token is for the resource: {access}"
    );
    // Gatehouse names the client in `azp` and has no `client_id` claim (the fake follows it).
    assert_eq!(access["azp"], "meldframe-agent", "{access}");
    assert!(access.get("client_id").is_none(), "{access}");
    // The web client is still there beside it.
    let redirect = "http%3A%2F%2F127.0.0.1%3A4999%2Fv1%2Fauth%2Fcallback";
    assert_eq!(get(&authorize(&s.issuer, redirect)).await.status, 302);
}

#[tokio::test]
async fn the_agent_client_has_no_redirect_but_its_own() {
    let s = serve_with("http://127.0.0.1:4999", &AGENT);
    for other in [
        // Another port, another path, the web client's callback and the same address with a fragment.
        "http%3A%2F%2F127.0.0.1%3A33419%2Fcallback",
        "http%3A%2F%2F127.0.0.1%3A33418%2Fother",
        "http%3A%2F%2F127.0.0.1%3A4999%2Fv1%2Fauth%2Fcallback",
        "http%3A%2F%2F127.0.0.1%3A33418%2Fcallback%23x",
    ] {
        let url = agent_authorize(&s.issuer).replace(
            "http%3A%2F%2F127.0.0.1%3A33418%2Fcallback&code_challenge",
            &format!("{other}&code_challenge"),
        );
        let bad = get(&url).await;
        assert_eq!(bad.status, 400, "{other}: {}", bad.text());
        assert!(
            bad.header("location").is_none(),
            "{other}: no redirect is issued"
        );
    }
}

#[tokio::test]
async fn the_agent_client_needs_the_pkce_verifier_of_its_challenge() {
    let s = serve_with("http://127.0.0.1:4999", &AGENT);
    // A positive control first: the right verifier is taken, so the refusals below are the verifier's.
    let code = agent_code(&s.issuer).await;
    assert_eq!(
        agent_token(&s.issuer, &code, Some(VERIFIER)).await.status,
        200
    );
    for verifier in [
        None,
        Some("x".repeat(43)),
        Some("a".repeat(42)),
        Some("A".repeat(43)),
    ] {
        let code = agent_code(&s.issuer).await;
        let refused = agent_token(&s.issuer, &code, verifier.as_deref()).await;
        assert_eq!(refused.status, 400, "{verifier:?}: {}", refused.text());
        assert!(refused.json().get("access_token").is_none(), "{verifier:?}");
    }
}

#[test]
fn it_refuses_a_half_or_a_bad_agent_client() {
    let origin = ["--origin", "http://127.0.0.1:4999"];
    let run = |env: &[(&str, &str)]| {
        let out = command(&origin, Some(SECRET))
            .envs(env.iter().copied())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{env:?}");
        assert!(out.stdout.is_empty());
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    assert!(run(&AGENT[..1]).contains("MELDFRAME_FAKE_IDP_AGENT"));
    assert!(run(&AGENT[1..]).contains("MELDFRAME_FAKE_IDP_AGENT"));
    for bad in [
        "https://127.0.0.1:33418/callback",
        "http://example.com:33418/callback",
        "http://127.0.0.1/callback",
        "http://127.0.0.1:33418",
        "http://127.0.0.1:33418/callback#fragment",
    ] {
        let env = [AGENT[0], ("MELDFRAME_FAKE_IDP_AGENT_REDIRECT", bad)];
        assert!(
            run(&env).contains("MELDFRAME_FAKE_IDP_AGENT_REDIRECT"),
            "{bad}"
        );
    }
}

/// A listener that plays the server's back-channel route: one request, answered 200, its text handed back.
fn pretend_server() -> (u16, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        conn.set_read_timeout(Some(LIMIT)).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        while !got.windows(4).any(|w| w == b"\r\n\r\n") || !complete(&got) {
            let n = conn.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
        String::from_utf8_lossy(&got).into_owned()
    });
    (port, handle)
}

fn complete(got: &[u8]) -> bool {
    let text = String::from_utf8_lossy(got);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let want = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    body.len() >= want
}

#[tokio::test]
async fn ending_the_session_posts_a_logout_token_to_the_back_channel_of_the_server() {
    let (port, server) = pretend_server();
    let origin = format!("http://127.0.0.1:{port}");
    let s = serve(&origin);
    let redirect = format!("http%3A%2F%2F127.0.0.1%3A{port}%2Fv1%2Fauth%2Fcallback");
    let sent = get(&authorize(&s.issuer, &redirect)).await;
    let to = sent.header("location").unwrap().to_owned();
    let code = to.split("code=").nth(1).unwrap().split('&').next().unwrap();
    let form = format!(
        "grant_type=authorization_code&code={code}&code_verifier={VERIFIER}&client_id=meldframe-web\
         &client_secret={SECRET}&redirect_uri={redirect}"
    );
    let token = request(
        "POST",
        &format!("{}/token", s.issuer),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        form.as_bytes(),
        LIMIT,
    )
    .await
    .unwrap();
    assert_eq!(token.status, 200, "{}", token.text());
    let ended = get(&format!("{}/end-session?client_id=meldframe-web", s.issuer)).await;
    assert_eq!(ended.status, 200);
    let seen = server.join().unwrap();
    assert!(
        seen.starts_with("POST /v1/auth/backchannel-logout HTTP/1.1"),
        "{seen}"
    );
    assert!(seen.contains("logout_token="), "{seen}");
}

#[tokio::test]
async fn the_secret_is_in_no_line_it_prints() {
    let s = serve("http://127.0.0.1:4999");
    let _ = get(&format!("{}/.well-known/openid-configuration", s.issuer)).await;
    std::thread::sleep(Duration::from_millis(200));
    let lines: Vec<String> = s.seen.try_iter().collect();
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|l| !l.contains(SECRET)), "{lines:?}");
}

fn fails(args: &[&str], secret: Option<&str>) -> String {
    let out = command(args, secret).output().unwrap();
    assert_eq!(out.status.code(), Some(2), "{args:?}");
    assert!(
        out.stdout.is_empty(),
        "nothing is printed on stdout when it refuses"
    );
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!err.contains(SECRET), "{err}");
    err
}

#[test]
fn it_refuses_what_it_could_not_serve_rightly() {
    let origin = ["--origin", "http://127.0.0.1:4999"];
    assert!(fails(&[], Some(SECRET)).contains("--origin"));
    assert!(fails(&origin, None).contains("MELDFRAME_FAKE_IDP_CLIENT_SECRET"));
    assert!(fails(&origin, Some("short")).contains("MELDFRAME_FAKE_IDP_CLIENT_SECRET"));
    for bad in [
        "https://127.0.0.1:4999",
        "http://example.com:4999",
        "http://127.0.0.1",
        "http://127.0.0.1:0",
        "http://127.0.0.1:4999/path",
        "http://127.0.0.1:4999/",
    ] {
        assert!(
            fails(&["--origin", bad], Some(SECRET)).contains("--origin"),
            "{bad}"
        );
    }
    assert!(fails(&["--origin"], Some(SECRET)).contains("--origin"));
    assert!(
        fails(
            &[
                "--origin",
                "http://127.0.0.1:4999",
                "--origin",
                "http://127.0.0.1:4998"
            ],
            Some(SECRET)
        )
        .contains("twice")
    );
    assert!(
        fails(
            &["--origin", "http://127.0.0.1:4999", "--port", "1"],
            Some(SECRET)
        )
        .contains("not understood")
    );
}
