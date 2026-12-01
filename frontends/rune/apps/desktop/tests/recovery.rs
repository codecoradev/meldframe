//! The document is on the server (E8.5.4): a desktop client that loses all its state, as a crash does, starts again and loads
//! the file over the network, with every edit that reached the server and nothing else. Against the real server binary like
//! `net.rs` (without `MELDFRAME_SERVER_BIN` every test prints SKIPPED and passes; `MELDFRAME_REQUIRE_SERVER=1` makes that a
//! failure). The client keeps no copy of the document on disk: the only files it writes are the flight recorder's, and the
//! tests of `flight.rs` look for the document in those.

use meldframe_app::Connection;
use meldframe_desktop::{State, WINDOW_SIZE, spec};
use meldframe_net::Config;
use meldframe_ui_rune::BAR_HEIGHT;
use rune::{Env, Runtime};
use std::time::{Duration, Instant};

#[path = "../../../crates/os/meldframe-net/tests/common/server.rs"]
mod server;
use server::{ACTOR, Server};

/// A page with a card, and a rectangle in the card at x = 10.
const FILE: &str = r##"[
  {"key":"k1","command":{"type":"addNode","node":{"id":"f1","type":"frame","x":100,"y":100,"w":300,"h":200,"fill":"#ffffff"}}},
  {"key":"k2","command":{"type":"addNode","node":{"id":"r1","type":"rect","parentId":"f1","x":10,"y":10,"w":50,"h":40,"fill":"#3366cc"}}}
]"##;
/// What the coarse nudge adds to x.
const NUDGE: f64 = 10.0;

fn window(config: Config) -> Runtime<State> {
    rune::text::set_system_fonts(false);
    let mut rt = rune::App::new(spec(State::offline))
        .init(move || State::connect(config))
        .headless_runtime(WINDOW_SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn pump(rt: &mut Runtime<State>, what: &str, done: impl Fn(&Runtime<State>) -> bool) {
    let start = Instant::now();
    let mut t = 0.0;
    loop {
        t += 0.02;
        rt.frame(t);
        if done(rt) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn click(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

fn click_key(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    click(rt, x, y);
}

/// The x of a node and the sequence number, as the server holds them.
fn server_view(server: &Server, file: &str, id: &str) -> (f64, u64) {
    let (status, body) = server.request("GET", &format!("/v1/files/{file}"), None);
    assert_eq!(status, 200, "{body}");
    let snapshot: serde_json::Value = serde_json::from_str(&body).expect("a snapshot");
    let node = snapshot["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .find(|n| n["id"] == id)
        .expect("the node");
    (
        node["x"].as_f64().expect("an x"),
        snapshot["seq"].as_u64().expect("a seq"),
    )
}

fn live(server: &Server, file: &str, nodes: usize) -> Runtime<State> {
    let config = Config::new(&server.url(), file, ACTOR, &server.token).expect("a config");
    let mut rt = window(config);
    pump(&mut rt, "the file and a live connection", |rt| {
        rt.state.app().state().connection == Connection::Live
            && rt.state.app().nodes().len() == nodes
    });
    rt
}

fn x_in_window(rt: &Runtime<State>, id: &str) -> f64 {
    rt.state
        .app()
        .nodes()
        .iter()
        .find(|n| n.id == id)
        .expect("the node")
        .x
}

#[test]
fn a_client_that_loses_all_its_state_loads_the_document_again_with_every_edit_that_reached_the_server()
 {
    let Some(server) = Server::start() else {
        return;
    };
    assert_eq!(server.apply("rec1", FILE).0, 200);
    let mut first = live(&server, "rec1", 2);
    click(&mut first, 120.0, BAR_HEIGHT + 120.0);
    click_key(&mut first, "move");
    pump(&mut first, "the op to be confirmed", |rt| {
        rt.state.app().state().pending.is_empty()
    });
    assert_eq!(
        server_view(&server, "rec1", "r1").0,
        10.0 + NUDGE,
        "the edit is on the server"
    );
    // Another actor adds a node while the first client is open.
    let added = r##"[{"key":"o1","command":{"type":"addNode","node":{"id":"r2","type":"rect","parentId":"f1","x":70,"y":10,"w":20,"h":20,"fill":"#cc3333"}}}]"##;
    assert_eq!(server.apply_as_other("rec1", added).0, 200);
    // The crash: the window, its state and its network threads are gone, and nothing is kept.
    drop(first);
    let second = live(&server, "rec1", 3);
    let (x, seq) = server_view(&server, "rec1", "r1");
    assert_eq!(
        x_in_window(&second, "r1"),
        x,
        "the move that reached the server before the crash is there"
    );
    assert!(
        second.state.app().nodes().iter().any(|n| n.id == "r2"),
        "so is the node another actor added"
    );
    assert_eq!(
        second.state.app().state().confirmed_seq,
        seq,
        "the new client is at the server's sequence number"
    );
    assert!(second.state.app().state().pending.is_empty());
    assert!(second.state.notice().is_none());
}

#[test]
fn an_edit_that_never_reached_the_server_is_lost_with_the_client_and_the_document_is_the_servers() {
    let Some(server) = Server::start() else {
        return;
    };
    assert_eq!(server.apply("rec2", FILE).0, 200);
    let mut first = live(&server, "rec2", 2);
    click(&mut first, 120.0, BAR_HEIGHT + 120.0);
    server.cut();
    pump(&mut first, "the cut to show", |rt| {
        rt.state.app().state().connection != Connection::Live
    });
    click_key(&mut first, "move");
    assert_eq!(
        first.state.app().state().pending.len(),
        1,
        "the edit waits in the client"
    );
    assert_eq!(
        server_view(&server, "rec2", "r1").0,
        10.0,
        "and is not on the server"
    );
    drop(first);
    let second = live(&server, "rec2", 2);
    assert_eq!(
        x_in_window(&second, "r1"),
        10.0,
        "the unsent edit died with the client: this is the limit, and it is said"
    );
    assert_eq!(server_view(&server, "rec2", "r1").0, 10.0);
}

/// The client of the process-kill test, run as a child of this very test binary (`--exact`, with the variables below): it
/// goes live, selects and moves a node, waits for the server to confirm, says READY and waits to be killed. Without the
/// variables it does nothing.
#[test]
fn recovery_child_session() {
    let (Ok(url), Ok(token), Ok(file)) = (
        std::env::var("MELDFRAME_RECOVERY_URL"),
        std::env::var("MELDFRAME_RECOVERY_TOKEN"),
        std::env::var("MELDFRAME_RECOVERY_FILE"),
    ) else {
        return;
    };
    let config = Config::new(&url, &file, ACTOR, &token).expect("a config");
    let mut rt = window(config);
    pump(&mut rt, "the file and a live connection", |rt| {
        rt.state.app().state().connection == Connection::Live && rt.state.app().nodes().len() == 2
    });
    click(&mut rt, 120.0, BAR_HEIGHT + 120.0);
    click_key(&mut rt, "move");
    pump(&mut rt, "the op to be confirmed", |rt| {
        rt.state.app().state().pending.is_empty()
    });
    println!("READY");
    std::thread::sleep(Duration::from_secs(120));
}

#[test]
fn a_client_process_that_is_killed_leaves_the_document_to_the_server_and_a_new_process_loads_it() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let Some(server) = Server::start() else {
        return;
    };
    assert_eq!(server.apply("rec3", FILE).0, 200);
    /// The client process, killed and waited for when the test ends, whether it passed or an assertion failed first.
    struct Client(std::process::Child);
    impl Drop for Client {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let child = Command::new(std::env::current_exe().expect("this test binary"))
        .args([
            "--exact",
            "recovery_child_session",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("MELDFRAME_RECOVERY_URL", server.url())
        .env("MELDFRAME_RECOVERY_TOKEN", &server.token)
        .env("MELDFRAME_RECOVERY_FILE", "rec3")
        .stdout(Stdio::piped())
        .spawn()
        .expect("the client process");
    let mut child = Client(child);
    let mut lines = BufReader::new(child.0.stdout.take().expect("stdout")).lines();
    let start = Instant::now();
    loop {
        let line = lines
            .next()
            .expect("the client ended before it was ready")
            .expect("a line");
        if line.contains("READY") {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the client was not ready"
        );
    }
    assert_eq!(
        server_view(&server, "rec3", "r1").0,
        10.0 + NUDGE,
        "the edit reached the server before the kill"
    );
    // A kill with no warning (SIGKILL on Unix): no destructor runs, nothing is flushed.
    child.0.kill().expect("kill");
    let status = child.0.wait().expect("wait");
    assert!(
        !status.success(),
        "the client did not end by itself: {status:?}"
    );
    let reloaded = live(&server, "rec3", 2);
    assert_eq!(
        x_in_window(&reloaded, "r1"),
        10.0 + NUDGE,
        "a new process loads the document with the edit that was confirmed"
    );
    assert!(reloaded.state.app().state().pending.is_empty());
}
