//! The real `meldframe-server` binary as a child process, with an empty environment but the variables a test names, and a
//! plain HTTP client for it. The pipes are read to the end: a closed pipe makes the server's next `println!` panic.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

pub const TOKEN: &str = "0123456789abcdef-token";

pub struct Running {
    child: Child,
    pub port: u16,
    /// What the server printed before it said where it listens.
    pub lines: Vec<String>,
}

impl Running {
    /// Stops the server now (a test that starts it again on the same port and the same database calls this first).
    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A port nobody listens on now (the server prints the address it was given, so a test must know the port first).
pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn spawn_on(port: u16, vars: &[(&str, &str)], dev: bool) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_meldframe-server"));
    command
        .env_clear()
        .env("MELDFRAME_LISTEN", format!("127.0.0.1:{port}"));
    if dev {
        command.env("MELDFRAME_DEV_TOKENS", format!("{TOKEN}:ws_1:agent:t"));
    }
    command
        .envs(vars.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the server binary starts")
}

/// The server up and answering, with `vars` in its environment and a development token.
pub fn start(vars: &[(&str, &str)]) -> Running {
    start_at(free_port(), vars, true)
}

/// The same on a port the test chose (a public origin names it) and, with `dev` false, with no development token.
pub fn start_at(port: u16, vars: &[(&str, &str)], dev: bool) -> Running {
    let mut child = spawn_on(port, vars, dev);
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut lines = Vec::new();
        let mut sent = false;
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if sent {
                continue;
            }
            let done = line.starts_with("listening on ");
            lines.push(line);
            if done {
                sent = true;
                let _ = tx.send(std::mem::take(&mut lines));
            }
        }
    });
    let mut err = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::sink());
    });
    let lines = rx
        .recv_timeout(Duration::from_secs(120))
        .expect("the server says where it listens");
    assert_eq!(
        lines.last().unwrap(),
        &format!("listening on 127.0.0.1:{port}")
    );
    // The line is printed before the first accept: wait until the health route answers.
    let up = (0..200).any(|_| {
        let ok = std::net::TcpStream::connect(("127.0.0.1", port))
            .and_then(|mut c| {
                c.write_all(
                    b"GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
                )?;
                let mut answer = String::new();
                c.read_to_string(&mut answer)?;
                Ok(answer.starts_with("HTTP/1.1 200"))
            })
            .unwrap_or(false);
        if !ok {
            std::thread::sleep(Duration::from_millis(50));
        }
        ok
    });
    assert!(up, "the server did not answer on {port}");
    Running { child, port, lines }
}

/// What the server says on its standard error when it stops at start with `vars` in its environment (and exit code 1).
pub fn fails(vars: &[(&str, &str)]) -> String {
    fails_with(vars, true)
}

/// The same with `dev` false: no development token is given.
pub fn fails_with(vars: &[(&str, &str)], dev: bool) -> String {
    let out = spawn_on(free_port(), vars, dev).wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{vars:?}");
    assert!(!String::from_utf8_lossy(&out.stdout).contains("listening on"));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// One answer: the status, the headers (lower case names) and the text.
pub type Answer = (u16, Vec<(String, String)>, String);

pub async fn send(run: &Running, method: &str, path: &str, headers: &[(&str, &str)]) -> Answer {
    let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
    let mut req =
        reqwest::Client::new().request(method, format!("http://127.0.0.1:{}{path}", run.port));
    for (n, v) in headers {
        req = req.header(*n, *v);
    }
    let r = req.body("{}").send().await.unwrap();
    let status = r.status().as_u16();
    let headers = r
        .headers()
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_str().unwrap().to_owned()))
        .collect();
    (status, headers, r.text().await.unwrap())
}

pub async fn get(run: &Running, path: &str, headers: &[(&str, &str)]) -> Answer {
    send(run, "GET", path, headers).await
}

/// A POST that `/mcp` takes, with no credential.
pub async fn post_mcp(run: &Running, headers: &[(&str, &str)]) -> Answer {
    let mut all = vec![
        ("content-type", "application/json"),
        ("accept", "application/json, text/event-stream"),
    ];
    all.extend_from_slice(headers);
    send(run, "POST", "/mcp", &all).await
}

pub fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}
