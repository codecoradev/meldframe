//! The error page of the editor root (E8.3.3): a file that did not open is a page that says why instead of the editor, Try again
//! starts the load once more, and a problem after the file has loaded is a banner and not a page. The network half is the real one
//! (`meldframe-net`), against a stand-in that answers every request with one status the test sets, on the loopback address: the
//! page's words are `feedback-ui-rune`'s own tests; what is read here is when the shell shows it and what its button does. Headless
//! on Linux: no window, no GPU, and no real server (the stand-in answers a status and nothing else).

use feedback_ui_rune::keys;
use meldframe_app::{Action, Connection, Tool};
use meldframe_desktop::editor::{Root, spec};
use meldframe_desktop::{State, WINDOW_SIZE};
use meldframe_net::Config;
use rune::{Env, Runtime};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[allow(dead_code)]
mod common;
use common::design::{file, variables};

/// A server that answers each request with the status it holds and counts the requests.
struct Stand {
    url: String,
    status: Arc<AtomicU16>,
    hits: Arc<AtomicUsize>,
}

fn stand(status: u16) -> Stand {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    let status = Arc::new(AtomicU16::new(status));
    let hits = Arc::new(AtomicUsize::new(0));
    let (s, h) = (status.clone(), hits.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut seen = Vec::new();
            let mut buf = [0u8; 1024];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(&buf[..n]),
                }
            }
            h.fetch_add(1, Ordering::SeqCst);
            let reply = format!(
                "HTTP/1.1 {} Stand\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                s.load(Ordering::SeqCst)
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Stand { url, status, hits }
}

fn window(url: &str) -> Runtime<State> {
    let config = Config::new(url, "file_dev", "user:desktop", &"t".repeat(32)).expect("a config");
    rune::text::set_system_fonts(false);
    let mut rt = rune::App::new(spec(Root::Editor, State::offline))
        .init(move || State::connect(config))
        .headless_runtime(WINDOW_SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn element(rt: &Runtime<State>, key: &str) -> Option<rune::ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn text(rt: &Runtime<State>, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

/// Run frames, as the window does, until `done` or ten seconds have passed.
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

fn click(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

fn page_shown(rt: &Runtime<State>) -> bool {
    element(rt, keys::ERROR_PAGE).is_some()
}

#[test]
fn a_file_that_did_not_open_is_a_page_that_says_why_in_place_of_the_editor() {
    // The status of the load, the title the page gives it, and a part of its detail.
    let cases = [
        (401, "The server did not accept this app", "answered 401"),
        (403, "No access to this file", "answered 403"),
        (500, "The server could not open the file", "answered 500"),
    ];
    for (status, title, detail) in cases {
        let server = stand(status);
        let mut rt = window(&server.url);
        assert!(!page_shown(&rt), "the window opens at once on the editor");
        pump(&mut rt, "the error page", page_shown);
        assert_eq!(
            text(&rt, keys::ERROR_TITLE).as_deref(),
            Some(title),
            "{status}"
        );
        assert!(
            text(&rt, "detail-text").is_some_and(|t| t.contains(detail)),
            "{status}: {:?}",
            text(&rt, "detail-text")
        );
        assert!(
            element(&rt, "canvas-host").is_none(),
            "the editor is not drawn"
        );
        assert!(element(&rt, keys::ERROR_AGAIN).is_some_and(|b| b.focusable));
    }
}

#[test]
fn a_server_that_is_not_there_is_the_page_for_no_answer() {
    // Nothing listens on port 1.
    let mut rt = window("http://127.0.0.1:1");
    pump(&mut rt, "the error page", page_shown);
    assert_eq!(
        text(&rt, keys::ERROR_TITLE).as_deref(),
        Some("Can't reach the server")
    );
}

#[test]
fn try_again_starts_the_load_once_more_and_the_page_goes_when_the_file_opens() {
    let server = stand(500);
    let mut rt = window(&server.url);
    pump(&mut rt, "the error page", page_shown);
    // Something the person did with the app that the new load must not keep: the tool.
    rt.update(|s, _| s.act(Action::SetTool { tool: Tool::Frame }));
    assert_eq!(rt.state.app().state().tool, Tool::Frame);
    // The server now has the file (it answers 404 for a file it does not know, which the app loads as an empty one).
    server.status.store(404, Ordering::SeqCst);
    click(&mut rt, keys::ERROR_AGAIN);
    assert_eq!(
        rt.state.app().state().tool,
        Tool::Select,
        "a fresh app: the press did not wait for the backoff"
    );
    // The file loaded (empty), the page is gone, and the editor says what it has: with the connection out of `Connecting` the empty
    // state is drawn (the stand-in refuses the live socket, so the window goes offline).
    pump(&mut rt, "the empty state of the editor", |rt| {
        !page_shown(rt) && element(rt, keys::EMPTY).is_some()
    });
    assert!(rt.state.app().nodes().is_empty());
}

#[test]
fn a_problem_after_the_file_loaded_is_a_banner_over_the_editor_and_not_a_page() {
    let server = stand(404);
    let mut rt = window(&server.url);
    pump(&mut rt, "the editor", |rt| {
        element(rt, "canvas-host").is_some() && rt.state.app().nodes().is_empty()
    });
    // The stand-in answers the live socket's request with 404 as well, so the connection is in trouble after the load.
    pump(&mut rt, "a connection that is not live", |rt| {
        !matches!(
            rt.state.app().state().connection,
            Connection::Connecting | Connection::Live
        )
    });
    assert!(!page_shown(&rt), "the file is open: this is a banner");
    assert!(element(&rt, "canvas-host").is_some());
    assert!(
        server.hits.load(Ordering::SeqCst) >= 2,
        "the load and a try at the socket"
    );
}

#[test]
fn a_reload_the_app_refuses_is_not_a_file_that_opened() {
    let server = stand(500);
    let mut rt = window(&server.url);
    pump(&mut rt, "the error page", page_shown);
    // Two nodes with one id: the app layer cannot hold that file and says it refused.
    let mut nodes = file();
    nodes.push(nodes[0].clone());
    rt.update(|s, _| {
        s.act(Action::Reload {
            now_ms: 0,
            nodes,
            variables: variables(),
            seq: 0,
            applied: Vec::new(),
        })
    });
    rt.frame(0.0);
    assert!(
        rt.state.app().nodes().is_empty(),
        "the app kept the file it had"
    );
    assert!(page_shown(&rt), "the page stays: nothing opened");
}

/// The web script reads the focus on the page's heading when the page shows (`feedback-e2e.mjs`, the alert with the heading focused)
/// and presses Space on Try again. The shell does not move the focus to the page (`feedback-ui-rune` offers `ERROR_TITLE_KEY` for a
/// host that does and this one does not), so Try again needs a Tab; with the focus there Space asks again at once. This pins the
/// gap and fails when the shell takes the focus to the page: then the answer is the heading's, as in the web script.
#[test]
fn known_gap_the_error_page_does_not_take_the_focus_and_try_again_needs_a_tab_and_then_space() {
    use rune::Key;
    let server = stand(500);
    let mut rt = window(&server.url);
    pump(&mut rt, "the error page", page_shown);
    let on = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    };
    assert_eq!(on(&rt), None, "nothing on the page has the focus");
    rt.key(rune::KeyEvent::from(Key::Tab));
    rt.frame(0.0);
    assert_eq!(
        on(&rt).as_deref(),
        Some(keys::ERROR_AGAIN),
        "one Tab reaches Try again"
    );
    let asked = server.hits.load(Ordering::SeqCst);
    server.status.store(404, Ordering::SeqCst);
    rt.key(rune::KeyEvent::from(Key::Text(" ".into())));
    rt.frame(0.0);
    pump(&mut rt, "a new request", |_| {
        server.hits.load(Ordering::SeqCst) > asked
    });
}
