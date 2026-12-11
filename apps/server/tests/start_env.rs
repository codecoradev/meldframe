//! The real binary reads its limits from the environment at start: a bad value stops it with a message that names the
//! variable, and a good one shows in the one line of effective values printed once.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The server process, killed when the guard goes out of scope.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(vars: &[(&str, &str)]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_meldframe-server"))
        .env_clear()
        .env("MELDFRAME_LISTEN", "127.0.0.1:0")
        .env(
            "MELDFRAME_DEV_TOKENS",
            "0123456789abcdef-token:ws_1:agent:t",
        )
        .envs(vars.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the server binary starts")
}

#[test]
fn a_bad_value_stops_the_start_and_names_the_variable() {
    for (name, value) in [
        ("MELDFRAME_MAX_CONNECTIONS", "0"),
        ("MELDFRAME_DB_POOL", "101"),
        ("MELDFRAME_WS_IDLE_SECS", ""),
        ("MELDFRAME_SHUTDOWN_SECS", "0"),
        ("MELDFRAME_LIVE_MAX_STREAMS", "many"),
        ("MELDFRAME_CLIENT_KINDS", "phone"),
        ("MELDFRAME_CLIENT_KINDS", ""),
        ("MELDFRAME_LOG", "loud"),
        ("MELDFRAME_LOG", ""),
        ("MELDFRAME_LOG_FORMAT", "xml"),
        ("MELDFRAME_METRICS_LISTEN", "0.0.0.0:9100"),
        ("MELDFRAME_METRICS_LISTEN", "localhost:9100"),
        ("MELDFRAME_MIN_CLIENT_VERSION", "0.3.0"),
        ("MELDFRAME_MIN_CLIENT_VERSION", "desktop=0.3"),
        // A kind for a token that is not listed.
        ("MELDFRAME_DEV_TOKEN_KINDS", "no-such-token-000000=web"),
    ] {
        let out = start(&[(name, value)]).wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{name}={value:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(name), "{name}={value:?}: {err}");
    }
}

#[test]
fn the_effective_values_are_printed_once_at_start() {
    let mut run = Running(start(&[
        ("MELDFRAME_MAX_CONNECTIONS", "300"),
        ("MELDFRAME_LIVE_STREAMS_PER_FILE", "7"),
        ("MELDFRAME_DB_POOL", "12"),
    ]));
    let out = run.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if line.starts_with("limits ") {
                let _ = tx.send(line);
                break;
            }
        }
    });
    let line = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("the server prints its limits");
    assert!(line.contains("max_connections=300"), "{line}");
    // The per-client cap keeps its default of 32, which is under the new connection cap.
    assert!(line.contains("max_connections_per_client=32"), "{line}");
    assert!(line.contains("live_streams_per_file=7"), "{line}");
    assert!(line.contains("live_max_streams=1024"), "{line}");
    assert!(line.contains("db_pool=12"), "{line}");
    assert!(line.contains("ws_idle_secs=120"), "{line}");
    assert!(line.contains("shutdown_secs=10"), "{line}");
    assert!(
        line.contains("log=info log_format=text metrics=off"),
        "{line}"
    );
    assert!(!line.contains("token"), "{line}");
}
