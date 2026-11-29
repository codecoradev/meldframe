//! The real binary and the real signals (Linux and macOS: it sends SIGTERM with the `kill` command): the first signal
//! tells every live client to go away with close code 1001 and the process then exits 0; with a call still in flight it
//! waits, and a second signal ends it at once.
#![cfg(unix)]

use futures_util::StreamExt;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio_tungstenite::tungstenite::{
    Message, client::IntoClientRequest, protocol::frame::coding::CloseCode,
};

const TOKEN: &str = "0123456789abcdef-token";

/// The server process, killed when the guard goes out of scope, and what it printed.
struct Server {
    child: Child,
    port: u16,
    printed: Arc<Mutex<Vec<String>>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    fn start(shutdown_secs: &str) -> Server {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let mut child = Command::new(env!("CARGO_BIN_EXE_meldframe-server"))
            .env_clear()
            .env("MELDFRAME_LISTEN", format!("127.0.0.1:{port}"))
            .env("MELDFRAME_DEV_TOKENS", format!("{TOKEN}:ws_1:agent:t"))
            .env("MELDFRAME_SHUTDOWN_SECS", shutdown_secs)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the server binary starts");
        let out = child.stdout.take().unwrap();
        let printed = Arc::new(Mutex::new(Vec::new()));
        let (lines, ready) = (printed.clone(), mpsc::channel());
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let limits = line.starts_with("limits ");
                lines.lock().unwrap().push(line);
                if limits {
                    let _ = ready.0.send(());
                }
            }
        });
        ready
            .1
            .recv_timeout(Duration::from_secs(60))
            .expect("the server is listening");
        Server {
            child,
            port,
            printed,
        }
    }

    fn signal(&self) {
        let status = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .expect("the kill command runs");
        assert!(status.success());
    }

    /// The exit code, if the process ended within `limit`.
    fn exit_within(&mut self, limit: Duration) -> Option<Option<i32>> {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status.code());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    fn printed(&self, what: &str) -> bool {
        self.printed
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains(what))
    }
}

#[tokio::test]
async fn sigterm_closes_every_live_socket_with_1001_and_the_process_exits_0() {
    let mut server = Server::start("5");
    let mut req = format!("ws://127.0.0.1:{}/v1/live/file_a", server.port)
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {TOKEN}").parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let hello = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .unwrap();
    assert!(matches!(hello, Some(Ok(Message::Text(_)))), "{hello:?}");
    server.signal();
    let close = loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next()).await {
            Ok(Some(Ok(Message::Close(c)))) => break c,
            Ok(Some(Ok(_))) => {}
            other => panic!("no close frame: {other:?}"),
        }
    };
    assert_eq!(
        close.expect("a close frame with a code").code,
        CloseCode::Away
    );
    assert_eq!(
        server.exit_within(Duration::from_secs(10)),
        Some(Some(0)),
        "the server exits 0 once the connections have ended"
    );
    assert!(server.printed("shutting down"));
    assert!(server.printed("stopped: every connection ended"));
}

#[tokio::test]
async fn a_call_in_flight_holds_the_shutdown_and_a_second_signal_ends_it_at_once() {
    let mut server = Server::start("60");
    // A request whose body never finishes keeps a call in flight.
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", server.port))
        .await
        .unwrap();
    let head = format!(
        "POST /v1/files/file_a/tools/example_edit HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: application/json\r\nContent-Length: 1000\r\n\r\n{{\"ops\":"
    );
    s.write_all(head.as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    server.signal();
    // It waits for the request: up to 60 s, and the request's own body time (10 s) is longer than this check.
    assert_eq!(server.exit_within(Duration::from_secs(2)), None);
    assert!(server.printed("shutting down"));
    server.signal();
    let code = server
        .exit_within(Duration::from_secs(5))
        .expect("the second signal ends the process at once");
    assert_eq!(code, Some(1));
}
