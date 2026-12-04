//! The development script and the real binary (ADR-0022, slice 14): the two lines of `scripts/dev.sh` that name who the
//! development editor is live in `scripts/dev-env.sh`, and this test runs that file in a clean shell and starts the
//! server binary on what it exported, as `just dev` does. The editor of `just dev` opens as `agent:dev`; it must be a
//! person, so the list routes tell it that it may review and make a checkpoint, and an agent given a token of its own
//! is told neither. `scripts/dev-env-test.sh` checks the exported text in the shell; this checks what the server makes
//! of it. Unix only: the script is bash.
#![cfg(unix)]

use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const EDITOR: &str = "mf_dev_0123456789abcdef0123456789abcdef";
const AGENT: &str = "tok-claude-000000-abcdef";
const FRIEND: &str = "tok-friend-00000-abcdef";

/// What `dev_export_identity` exports for a token, run in a clean shell from the root of the repository: the value of
/// `MELDFRAME_DEV_TOKENS` and the value of `MELDFRAME_REVIEWERS`, given a list that was already in the environment.
fn exported(already: Option<&str>) -> (String, String) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut c = Command::new("bash");
    c.current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default());
    if let Some(list) = already {
        c.env("MELDFRAME_REVIEWERS", list);
    }
    let out = c
        .arg("-c")
        .arg(
            r#". scripts/dev-env.sh; dev_export_identity "$1"; printf '%s\n%s' "$MELDFRAME_DEV_TOKENS" "$MELDFRAME_REVIEWERS""#,
        )
        .arg("_")
        .arg(EDITOR)
        .output()
        .expect("bash runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let (tokens, reviewers) = text.split_once('\n').expect("two lines");
    (tokens.to_owned(), reviewers.to_owned())
}

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The binary on the environment the script made, plus the other tokens a person puts in `.env` beside the editor's.
fn start(tokens: &str, reviewers: &str) -> Server {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_meldframe-server"))
        .env_clear()
        .env("MELDFRAME_DEV_TOKENS", tokens)
        .env("MELDFRAME_REVIEWERS", reviewers)
        .env("MELDFRAME_LISTEN", format!("127.0.0.1:{port}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the server binary starts");
    let out = child.stdout.take().unwrap();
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
    Server { child, port }
}

impl Server {
    async fn flag(&self, token: &str, path: &str, key: &str) -> bool {
        let r = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{}{path}", self.port))
            .bearer_auth(token)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let body: Value = r.json().await.unwrap();
        body[key].as_bool().expect("a bool")
    }

    async fn can_review(&self, token: &str) -> bool {
        self.flag(token, "/v1/files/f/batches", "canReview").await
    }

    async fn can_create(&self, token: &str) -> bool {
        self.flag(token, "/v1/files/f/checkpoints", "canCreate")
            .await
    }
}

#[tokio::test]
async fn the_editor_of_just_dev_is_a_person_who_may_review_and_make_a_checkpoint() {
    let (tokens, reviewers) = exported(None);
    assert_eq!(reviewers, "agent:dev");
    let s = start(&tokens, &reviewers);
    assert!(s.can_review(EDITOR).await);
    assert!(s.can_create(EDITOR).await);
}

#[tokio::test]
async fn an_agent_with_a_token_of_its_own_is_not_the_editor() {
    // The agent of docs/quickstart-agent.md: another token in `.env`, an actor the list does not name.
    let (tokens, reviewers) = exported(None);
    let s = start(&format!("{tokens},{AGENT}:ws_dev:agent:claude"), &reviewers);
    assert!(s.can_review(EDITOR).await);
    assert!(!s.can_review(AGENT).await);
    assert!(!s.can_create(AGENT).await);
}

#[tokio::test]
async fn a_list_that_was_already_in_the_environment_is_kept_beside_the_editor() {
    let (tokens, reviewers) = exported(Some("person:ada"));
    assert_eq!(reviewers, "agent:dev,person:ada");
    let s = start(
        &format!("{tokens},{FRIEND}:ws_dev:person:ada,{AGENT}:ws_dev:agent:claude"),
        &reviewers,
    );
    assert!(s.can_review(EDITOR).await);
    assert!(s.can_review(FRIEND).await);
    assert!(!s.can_review(AGENT).await);
}
