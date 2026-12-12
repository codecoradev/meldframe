//! The real binary and the development adapter (ADR-0022, slice 14): `MELDFRAME_REVIEWERS` is the list of actors whose
//! `MELDFRAME_DEV_TOKENS` entries are people, and it means nothing else. A listed token is a person, so the list routes
//! tell it that it may review and make a checkpoint and the review route lets it in; every other token is an agent,
//! whatever it is called, and none of that is offered to it. A bad list stops the start, serving or not, with a message
//! that names the variable and repeats no entry and no token.
//!
//! The variable `MELDFRAME_DEV_TOKEN_KINDS` is another thing, the client kind (web, desktop, agent) of a token, and the
//! two compose: a token may be a person and a web client.

use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

const ADA: &str = "tok-ada-000000-abcdef";
const BOT: &str = "tok-bot-000000-abcdef";
const EVE: &str = "tok-eve-000000-abcdef";
const SPEC: &str = "tok-ada-000000-abcdef:ws_1:person:ada,tok-bot-000000-abcdef:ws_1:agent:bot,tok-eve-000000-abcdef:ws_1:person:eve";

/// The server process, killed when the guard goes out of scope, with what it printed to standard error.
struct Server {
    child: Child,
    port: u16,
    errors: Arc<Mutex<Vec<String>>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn command(port: Option<u16>, vars: &[(&str, &str)]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_meldframe-server"));
    c.env_clear().env("MELDFRAME_DEV_TOKENS", SPEC);
    if let Some(port) = port {
        c.env("MELDFRAME_LISTEN", format!("127.0.0.1:{port}"));
    }
    c.envs(vars.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

fn start(vars: &[(&str, &str)]) -> Server {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = command(Some(port), vars)
        .spawn()
        .expect("the server binary starts");
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let errors = Arc::new(Mutex::new(Vec::new()));
    let sink = errors.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(err).lines().map_while(Result::ok) {
            sink.lock().unwrap().push(line);
        }
    });
    let (ready, listening) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if line.starts_with("limits ") {
                let _ = ready.send(());
            }
        }
    });
    listening
        .recv_timeout(Duration::from_secs(60))
        .expect("the server is listening");
    Server {
        child,
        port,
        errors,
    }
}

impl Server {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    async fn send(&self, token: &str, method: reqwest::Method, path: &str) -> (u16, Value) {
        let mut req = reqwest::Client::new()
            .request(method.clone(), self.url(path))
            .bearer_auth(token);
        if method == reqwest::Method::PUT {
            req = req
                .header("content-type", "application/json")
                .body(r#"{"state":"accepted"}"#);
        }
        let r = req.send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn can_review(&self, token: &str) -> bool {
        let (status, body) = self
            .send(token, reqwest::Method::GET, "/v1/files/f/batches")
            .await;
        assert_eq!(status, 200, "{body}");
        body["canReview"].as_bool().expect("a bool")
    }

    async fn can_create(&self, token: &str) -> bool {
        let (status, body) = self
            .send(token, reqwest::Method::GET, "/v1/files/f/checkpoints")
            .await;
        assert_eq!(status, 200, "{body}");
        body["canCreate"].as_bool().expect("a bool")
    }

    /// The code of the answer to a review of batch 1 of a file that has none: `forbidden` for a caller the route does
    /// not let in, and `not_found` for one it does (it went past the gate and found no batch).
    async fn review_code(&self, token: &str) -> (u16, String) {
        let (status, body) = self
            .send(token, reqwest::Method::PUT, "/v1/files/f/batches/1/review")
            .await;
        let code = body["error"]["code"].as_str().unwrap_or("").to_owned();
        (status, code)
    }

    /// What the server wrote to its standard error besides the access log (one line for each request).
    fn printed(&self) -> String {
        let lines = self.errors.lock().unwrap();
        let other = lines.iter().filter(|l| !l.contains("meldframe::access:"));
        other.cloned().collect::<Vec<_>>().join("\n")
    }
}

#[tokio::test]
async fn a_listed_dev_actor_is_a_person_and_every_other_token_is_an_agent() {
    let s = start(&[("MELDFRAME_REVIEWERS", "person:ada")]);
    // The two lists say what the caller may do, by the kind the adapter gave its token.
    assert!(s.can_review(ADA).await);
    assert!(s.can_create(ADA).await);
    for token in [BOT, EVE] {
        assert!(!s.can_review(token).await, "{token}");
        assert!(!s.can_create(token).await, "{token}");
    }
    // The route agrees: the person passes the gate (and finds no batch), the agents are refused before they look.
    assert_eq!(s.review_code(ADA).await, (404, "not_found".to_owned()));
    for token in [BOT, EVE] {
        assert_eq!(s.review_code(token).await, (403, "forbidden".to_owned()));
    }
    assert_eq!(s.printed(), "", "a list that names a token says nothing");
}

#[tokio::test]
async fn an_actor_that_looks_like_a_person_is_an_agent_until_the_list_names_it() {
    // `person:eve` is named like a person and `agent:bot` like an agent; the list decides, and only by exact match.
    let s = start(&[("MELDFRAME_REVIEWERS", "agent:bot, person:ada ,,Person:eve")]);
    assert!(s.can_review(BOT).await);
    assert!(s.can_review(ADA).await);
    assert!(!s.can_review(EVE).await, "Person:eve is not person:eve");
    assert_eq!(s.review_code(BOT).await.0, 404);
    assert_eq!(s.review_code(EVE).await.0, 403);
}

#[tokio::test]
async fn without_the_variable_every_development_token_is_an_agent() {
    for vars in [
        &[][..],
        &[("MELDFRAME_REVIEWERS", "")][..],
        &[("MELDFRAME_REVIEWERS", " , ,")][..],
    ] {
        let s = start(vars);
        for token in [ADA, BOT, EVE] {
            assert!(!s.can_review(token).await, "{vars:?} {token}");
            assert!(!s.can_create(token).await, "{vars:?} {token}");
            assert_eq!(s.review_code(token).await.0, 403, "{vars:?} {token}");
        }
        assert_eq!(s.printed(), "", "an empty list is not a mistake");
    }
}

#[tokio::test]
async fn a_list_that_names_no_token_warns_and_nobody_may_review() {
    let s = start(&[("MELDFRAME_REVIEWERS", "person:ghost")]);
    for token in [ADA, BOT, EVE] {
        assert!(!s.can_review(token).await, "{token}");
    }
    let said = s.printed();
    assert!(
        said.contains("WARNING") && said.contains("MELDFRAME_REVIEWERS"),
        "{said}"
    );
    // A warning names the variable, never an actor of the list and never a token.
    assert!(!said.contains("ghost") && !said.contains("tok-"), "{said}");
}

#[tokio::test]
async fn the_list_and_the_client_kinds_are_two_settings_that_compose() {
    let kinds = format!("{ADA}=web,{BOT}=desktop");
    let s = start(&[
        ("MELDFRAME_REVIEWERS", "person:ada,agent:bot"),
        ("MELDFRAME_DEV_TOKEN_KINDS", &kinds),
    ]);
    // A person that is a web client and a person that is a desktop client are both people.
    assert!(s.can_review(ADA).await);
    assert!(s.can_review(BOT).await);
    assert!(!s.can_review(EVE).await);
    // Client kinds without the list make nobody a person.
    let s = start(&[("MELDFRAME_DEV_TOKEN_KINDS", &kinds)]);
    assert!(!s.can_review(ADA).await);
}

#[test]
fn a_bad_list_stops_the_start_serving_or_not_and_repeats_no_entry() {
    let too_many = (0..33)
        .map(|i| format!("agent:{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let long = "a".repeat(129);
    let bad = [
        ("ok,bad\u{200B}evil", "not an actor"),
        ("ok,\u{202E}evil", "not an actor"),
        ("ok,x\u{7}evil", "not an actor"),
        (long.as_str(), "not an actor"),
        (too_many.as_str(), "32"),
    ];
    for port in [None, Some(1)] {
        for (value, says) in bad {
            let out = command(port, &[("MELDFRAME_REVIEWERS", value)])
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1), "{port:?} {value:.20}");
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(err.contains("MELDFRAME_REVIEWERS"), "{err}");
            assert!(err.contains(says), "{err}");
            assert!(
                !err.contains("evil") && !err.contains("aaa") && !err.contains("tok-"),
                "no entry and no token is echoed: {err}"
            );
        }
    }
}

#[test]
fn a_list_that_is_not_text_stops_the_start() {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = std::ffi::OsStr::from_bytes(&[0x66, 0xff, 0x6f]);
        let out = command(None, &[])
            .env("MELDFRAME_REVIEWERS", bytes)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("MELDFRAME_REVIEWERS is not valid text"),
            "{err}"
        );
    }
}

#[test]
fn a_good_list_does_not_stop_a_start_that_serves_nothing() {
    // With no address to listen on the binary prints the registry and exits; a good list is no reason to refuse.
    let out = command(None, &[("MELDFRAME_REVIEWERS", "person:ada")])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
