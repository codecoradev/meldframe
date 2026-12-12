//! The real binary's log and counters (docs/operations.md, "Seeing what the server does"): a request that carries a
//! secret in every place leaves none of it on the standard error, a line names the template, the status and the kind
//! of the credential, the counters are served on a loopback listener that exists only when asked for, and the numbers
//! the server alone knows (ops written, live streams) are in them.

use futures_util::StreamExt;
use meldframe_protocol::Command;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command as Process, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const TOKEN: &str = "0123456789abcdef-token";
const SECRETS: [&str; 7] = [
    "SECRETFILE91",
    "SECRET-QUERY-92",
    "SECRET-BEARER-93",
    "SECRET-COOKIE-94",
    "SECRET-NAME-95",
    "SECRET-TEXT-96",
    "SECRET-KEY-97",
];

struct Running {
    child: Child,
    addr: SocketAddr,
    metrics: Option<SocketAddr>,
    stderr: Arc<Mutex<String>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Running {
    fn start(vars: &[(&str, &str)]) -> Running {
        let mut child = Process::new(env!("CARGO_BIN_EXE_meldframe-server"))
            .env_clear()
            .env("MELDFRAME_LISTEN", "127.0.0.1:0")
            .env("MELDFRAME_DEV_TOKENS", format!("{TOKEN}:ws_1:agent:t"))
            .envs(vars.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the server binary starts");
        let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let stderr = Arc::new(Mutex::new(String::new()));
        let sink = stderr.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let mut text = sink.lock().unwrap();
                text.push_str(&line);
                text.push('\n');
            }
        });
        let want_metrics = vars.iter().any(|(k, _)| *k == "MELDFRAME_METRICS_LISTEN");
        let (mut addr, mut metrics) = (None, None);
        let mut lines = BufReader::new(out).lines();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(60) {
            let Some(Ok(line)) = lines.next() else { break };
            if let Some(a) = line.strip_prefix("listening on ") {
                addr = a.parse().ok();
            }
            if let Some(a) = line.strip_prefix("metrics on ") {
                metrics = a.parse().ok();
            }
            // The metrics line comes after `limits`, so wait for it when the counters were asked for.
            if addr.is_some()
                && (metrics.is_some() || (!want_metrics && line.starts_with("limits ")))
            {
                break;
            }
        }
        // The rest of the standard output is read and dropped so the server never blocks on a full pipe.
        std::thread::spawn(move || lines.for_each(drop));
        Running {
            child,
            addr: addr.expect("the server prints its address"),
            metrics,
            stderr,
        }
    }

    fn log(&self) -> String {
        self.stderr.lock().unwrap().clone()
    }

    /// Waits until the log holds `line_count` lines.
    fn wait_for_lines(&self, line_count: usize) -> String {
        let started = Instant::now();
        loop {
            let log = self.log();
            if log.lines().count() >= line_count || started.elapsed() > Duration::from_secs(10) {
                return log;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// One request, raw (a client library would tidy the path and the headers that the tests send on purpose), and the
/// whole answer: head and body.
fn request(
    addr: SocketAddr,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut head = format!("{method} {target} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    stream.write_all(head.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    out
}

fn header(answer: &str, name: &str) -> Option<String> {
    answer.lines().take_while(|l| !l.is_empty()).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
    })
}

fn add_node() -> String {
    let node = serde_json::from_value(json!({
        "id": "n1", "type": "text", "name": "SECRET-NAME-95", "text": "SECRET-TEXT-96"
    }))
    .unwrap();
    let command = serde_json::to_value(Command::AddNode { node, index: None }).unwrap();
    json!({"ops": [{"key": "SECRET-KEY-97", "command": command}]}).to_string()
}

fn json_lines(log: &str) -> Vec<Value> {
    log.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect()
}

#[test]
fn a_request_with_a_secret_everywhere_leaves_none_of_it_on_the_standard_error() {
    let server = Running::start(&[
        ("MELDFRAME_LOG_FORMAT", "json"),
        ("MELDFRAME_METRICS_LISTEN", "127.0.0.1:0"),
    ]);
    // A refused credential, with a secret in the path, the query, the cookie and the bearer token.
    let refused = request(
        server.addr,
        "GET",
        "/v1/files/SECRETFILE91?token=SECRET-QUERY-92",
        &[
            ("Authorization", "Bearer SECRET-BEARER-93"),
            ("Cookie", "mf_sid=SECRET-COOKIE-94"),
        ],
        "",
    );
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
    // A write with the real token, the names and the text in the body.
    let written = request(
        server.addr,
        "POST",
        "/v1/files/SECRETFILE91/tools/example_edit?token=SECRET-QUERY-92",
        &[
            ("Authorization", &format!("Bearer {TOKEN}")),
            ("Content-Type", "application/json"),
        ],
        &add_node(),
    );
    assert!(written.starts_with("HTTP/1.1 200"), "{written}");

    let log = server.wait_for_lines(2);
    for secret in SECRETS.iter().copied().chain([TOKEN]) {
        assert!(!log.contains(secret), "{secret} is in the log:\n{log}");
    }
    let lines = json_lines(&log);
    let by_status = |status: u64| {
        lines
            .iter()
            .map(|l| &l["fields"])
            .find(|f| f["status"] == status)
            .unwrap_or_else(|| panic!("no line for {status}:\n{log}"))
    };
    let (no, yes) = (by_status(401), by_status(200));
    assert_eq!(no["principal"], "anonymous");
    assert_eq!(no["route"], "/v1/files/{file}");
    assert_eq!(yes["principal"], "agent");
    assert_eq!(yes["route"], "/v1/files/{file}/tools/{tool}");
    assert_eq!(yes["method"], "POST");
    assert!(yes["latency_ms"].is_u64());
    // The id in the line is the id the caller was given.
    assert_eq!(
        header(&written, "x-request-id").as_deref(),
        yes["request_id"].as_str()
    );
}

#[test]
fn the_counters_are_served_on_the_loopback_listener_and_hold_what_the_server_alone_knows() {
    let server = Running::start(&[("MELDFRAME_METRICS_LISTEN", "127.0.0.1:0")]);
    let counters = server.metrics.expect("the counters' address is printed");
    assert!(counters.ip().is_loopback());
    let write = |key: &str| {
        let node = serde_json::from_value(json!({"id": key, "type": "frame"})).unwrap();
        let command = serde_json::to_value(Command::AddNode { node, index: None }).unwrap();
        let body = json!({"ops": [{"key": key, "command": command}]}).to_string();
        request(
            server.addr,
            "POST",
            "/v1/files/file_a/tools/example_edit",
            &[
                ("Authorization", &format!("Bearer {TOKEN}")),
                ("Content-Type", "application/json"),
            ],
            &body,
        )
    };
    assert!(write("k1").starts_with("HTTP/1.1 200"));
    assert!(write("k2").starts_with("HTTP/1.1 200"));
    // A retried key writes nothing and is not counted.
    assert!(write("k2").starts_with("HTTP/1.1 200"));
    let text = request(counters, "GET", "/metrics", &[], "");
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(
        header(&text, "content-type").is_some_and(|t| t.starts_with("text/plain; version=0.0.4")),
        "{text}"
    );
    for line in [
        "meldframe_ops_applied_total 2",
        "meldframe_open_rooms 1",
        "meldframe_approvals_pending 0",
        "meldframe_live_streams 0",
        "meldframe_http_requests_total{route=\"/v1/files/{file}/tools/{tool}\",status_class=\"2xx\"} 3",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}:\n{text}");
    }
    // The counters are not on the API's listener, and nothing but /metrics is on theirs.
    assert!(
        !request(server.addr, "GET", "/metrics", &[], "").contains("meldframe_ops_applied_total")
    );
    assert!(request(counters, "GET", "/v1/health", &[], "").starts_with("HTTP/1.1 404"));
    assert!(!text.contains(TOKEN));
}

#[tokio::test]
async fn an_open_live_socket_is_a_stream_in_the_counters() {
    let server = Running::start(&[("MELDFRAME_METRICS_LISTEN", "127.0.0.1:0")]);
    let counters = server.metrics.unwrap();
    let mut socket = format!("ws://{}/v1/live/file_a", server.addr)
        .into_client_request()
        .unwrap();
    socket
        .headers_mut()
        .insert("authorization", format!("Bearer {TOKEN}").parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(socket).await.unwrap();
    let _hello = ws.next().await;
    let text = tokio::task::spawn_blocking(move || request(counters, "GET", "/metrics", &[], ""))
        .await
        .unwrap();
    assert!(
        text.lines().any(|l| l == "meldframe_live_streams 1"),
        "{text}"
    );
    // The upgrade is a request of its own, counted as the 101 it answered.
    assert!(text.contains("status_class=\"1xx\"} 1"), "{text}");
}

#[test]
fn with_nothing_set_there_is_no_counters_listener_and_the_default_level_logs_requests() {
    let server = Running::start(&[]);
    assert!(server.metrics.is_none());
    let health = request(server.addr, "GET", "/v1/health", &[], "");
    assert!(health.starts_with("HTTP/1.1 200"), "{health}");
    let log = server.wait_for_lines(1);
    assert!(
        log.contains("route=\"/v1/health\"") && log.contains("status=200"),
        "{log}"
    );
    assert!(log.contains("principal=\"anonymous\""), "{log}");
}

#[test]
fn a_level_above_info_writes_no_line_for_an_answered_request() {
    let server = Running::start(&[("MELDFRAME_LOG", "warn")]);
    assert!(request(server.addr, "GET", "/v1/health", &[], "").starts_with("HTTP/1.1 200"));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(server.log(), "", "an answered request is info");
}

#[test]
fn a_counters_port_that_is_taken_stops_the_start_before_anything_is_announced() {
    // A port that something else already holds.
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let wanted = taken.local_addr().unwrap().to_string();
    let out = Process::new(env!("CARGO_BIN_EXE_meldframe-server"))
        .env_clear()
        .env("MELDFRAME_LISTEN", "127.0.0.1:0")
        .env("MELDFRAME_DEV_TOKENS", format!("{TOKEN}:ws_1:agent:t"))
        .env("MELDFRAME_METRICS_LISTEN", &wanted)
        .stdin(Stdio::null())
        .output()
        .expect("the server binary runs");
    assert!(!out.status.success(), "the start is refused");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(stderr.contains("MELDFRAME_METRICS_LISTEN"), "{stderr}");
    assert!(
        !stdout.contains("listening on"),
        "nothing is announced as listening: {stdout}"
    );
    drop(taken);
}
