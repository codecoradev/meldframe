//! The request for the bytes of an image (`Net::fetch_asset`): what comes back as `Output::Asset` for the answers of a stand-in server
//! (always run) and for the real server binary (skipped without one, as `live.rs` is). The decoding and the limits on what an image
//! may be are the canvas host's, `canvas-ui-rune/tests/image_host.rs`; this is the network half's part: the right route, the bound on
//! the body, and every answer a server can give told as bytes, missing or failed.

use meldframe_net::{Config, Fetched, Net, Output};
use meldframe_protocol::MAX_ASSET_BYTES;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};

mod common;
use common::server::{ACTOR, Server};

const ID: &str = "3333333333333333333333333333333333333333333333333333333333333333";

/// A stand-in server that answers every request with `status` and `body`, and tells the request line it saw.
fn stand_in(status: u16, body: Vec<u8>) -> (u16, std::sync::mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let (seen, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let text = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = seen.send(text.lines().next().unwrap_or("").to_owned());
            if text.starts_with("GET /v1/assets/") {
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            } else {
                // The load of the file: not found, which is an empty file.
                let _ = write!(
                    stream,
                    "HTTP/1.1 404 X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
            }
        }
    });
    (port, lines)
}

fn net_to(port: u16, token: &str) -> Net {
    let config =
        Config::new(&format!("http://127.0.0.1:{port}"), "fa", ACTOR, token).expect("a config");
    Net::start(config, Arc::new(|| {}))
}

/// What the request for `ID` came to.
fn fetched(net: &Net) -> Fetched {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        for o in net.wait(Duration::from_millis(100)) {
            if let Output::Asset { id, fetched } = o {
                assert_eq!(id, ID);
                return fetched;
            }
        }
        assert!(Instant::now() < until, "no answer for the asset");
    }
}

#[test]
fn the_route_is_the_assets_of_the_server_and_each_answer_is_told_as_bytes_missing_or_failed() {
    let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
    for (status, body, want) in [
        (200, png.clone(), Fetched::Bytes(png.clone())),
        (404, b"{}".to_vec(), Fetched::Missing),
        (401, b"{}".to_vec(), Fetched::Failed("unavailable")),
        (403, b"{}".to_vec(), Fetched::Failed("unavailable")),
        (429, b"{}".to_vec(), Fetched::Failed("unavailable")),
        (500, b"oops".to_vec(), Fetched::Failed("unavailable")),
        (200, Vec::new(), Fetched::Failed("empty")),
    ] {
        let (port, lines) = stand_in(status, body);
        let net = net_to(port, "any-token-0123456789");
        net.fetch_asset(ID);
        assert_eq!(fetched(&net), want, "status {status}");
        let route = lines
            .try_iter()
            .find(|l| l.contains("/v1/assets/"))
            .expect("the request was made");
        assert_eq!(route, format!("GET /v1/assets/{ID} HTTP/1.1"));
    }
}

#[test]
fn a_body_longer_than_an_upload_can_be_is_too_large_and_is_not_read_to_the_end() {
    // Read up to one byte past the limit: one byte over is seen as too long, and a body that runs on past that is cut off at the
    // bound and told the same way; no bytes are handed over either time.
    for extra in [1, 4096, 3 * 1024 * 1024] {
        let (port, _) = stand_in(200, vec![7u8; MAX_ASSET_BYTES + extra]);
        let net = net_to(port, "any-token-0123456789");
        net.fetch_asset(ID);
        assert_eq!(
            fetched(&net),
            Fetched::Failed("too_large"),
            "{extra} bytes over"
        );
    }
    // A 404 with a long body is a missing asset, not a long one.
    let (port, _) = stand_in(404, vec![7u8; MAX_ASSET_BYTES + 10]);
    let net = net_to(port, "any-token-0123456789");
    net.fetch_asset(ID);
    assert_eq!(fetched(&net), Fetched::Missing);
    // The limit itself is a good answer.
    let (port, _) = stand_in(200, vec![7u8; MAX_ASSET_BYTES]);
    let net = net_to(port, "any-token-0123456789");
    net.fetch_asset(ID);
    assert!(matches!(fetched(&net), Fetched::Bytes(b) if b.len() == MAX_ASSET_BYTES));
}

#[test]
fn an_id_that_is_not_an_asset_id_makes_no_request() {
    let (port, lines) = stand_in(200, vec![1]);
    let net = net_to(port, "any-token-0123456789");
    for bad in ["../v1/files/f", "abc", &"A".repeat(64), ""] {
        net.fetch_asset(bad);
    }
    let until = Instant::now() + Duration::from_secs(10);
    let mut answered = 0;
    while answered < 4 && Instant::now() < until {
        for o in net.wait(Duration::from_millis(100)) {
            if let Output::Asset { fetched, .. } = o {
                assert_eq!(fetched, Fetched::Failed("unavailable"));
                answered += 1;
            }
        }
    }
    assert_eq!(answered, 4);
    assert!(
        !lines.try_iter().any(|l| l.contains("/v1/assets/")),
        "no request for a bad id reached the server"
    );
}

/// `POST /v1/assets` of raw bytes to the real server, the id it answers with.
fn upload(server: &Server, bytes: &[u8]) -> String {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", server.port)).expect("connects");
    let head = format!(
        "POST /v1/assets HTTP/1.0\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
        server.token,
        bytes.len()
    );
    stream.write_all(head.as_bytes()).expect("sent");
    stream.write_all(bytes).expect("sent");
    let mut text = String::new();
    stream.read_to_string(&mut text).expect("answered");
    assert!(
        text.starts_with("HTTP/1.0 200") || text.starts_with("HTTP/1.1 200"),
        "{text}"
    );
    let at = text.find("\"id\":\"").expect("an id") + 6;
    text[at..at + 64].to_owned()
}

#[test]
fn the_real_server_gives_back_the_bytes_it_was_given_and_says_missing_for_an_unknown_id() {
    let Some(server) = Server::start() else {
        return;
    };
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend((0..200u8).collect::<Vec<_>>());
    let id = upload(&server, &png);
    assert_eq!(id.len(), 64);
    let net = net_to(server_port(&server), &server.token);
    net.fetch_asset(&id);
    let until = Instant::now() + Duration::from_secs(20);
    let got = loop {
        let hit = net
            .wait(Duration::from_millis(100))
            .into_iter()
            .find_map(|o| match o {
                Output::Asset { id: got, fetched } if got == id => Some(fetched),
                _ => None,
            });
        if let Some(f) = hit {
            break f;
        }
        assert!(Instant::now() < until, "no answer");
    };
    assert_eq!(got, Fetched::Bytes(png), "the bytes the server was given");

    net.fetch_asset(ID);
    assert_eq!(
        fetched(&net),
        Fetched::Missing,
        "an asset that is not there"
    );
}

/// The rules of the route and of an answer, written once in `meldframe-net-core` and shared with the browser half.
#[test]
fn only_an_asset_id_makes_a_request_and_only_a_200_within_the_limit_gives_bytes() {
    use meldframe_net_core::{
        EMPTY, TOO_LARGE, UNAVAILABLE, asset_path, of_asset_answer, of_asset_oversize,
    };
    let id = "ab".repeat(32);
    assert_eq!(asset_path(&id), Some(format!("/v1/assets/{id}")));
    for bad in ["", "abc", "../v1/files", &"AB".repeat(32), &"ab".repeat(33)] {
        assert_eq!(asset_path(bad), None, "{bad}");
    }
    assert_eq!(of_asset_answer(200, vec![1, 2]), Fetched::Bytes(vec![1, 2]));
    assert_eq!(of_asset_answer(200, Vec::new()), Fetched::Failed(EMPTY));
    let edge = vec![0u8; MAX_ASSET_BYTES];
    assert_eq!(of_asset_answer(200, edge.clone()), Fetched::Bytes(edge));
    let over = vec![0u8; MAX_ASSET_BYTES + 1];
    assert_eq!(of_asset_answer(200, over), Fetched::Failed(TOO_LARGE));
    assert_eq!(of_asset_answer(404, vec![1]), Fetched::Missing);
    for status in [204, 301, 400, 401, 403, 429, 500, 503] {
        let answer = of_asset_answer(status, vec![1]);
        assert_eq!(answer, Fetched::Failed(UNAVAILABLE), "{status}");
    }
    // A body known to be too long is told by its status alone, with no bytes to hold.
    assert_eq!(of_asset_oversize(200), Fetched::Failed(TOO_LARGE));
    assert_eq!(of_asset_oversize(404), Fetched::Missing);
    for status in [204, 301, 400, 500] {
        assert_eq!(
            of_asset_oversize(status),
            Fetched::Failed(UNAVAILABLE),
            "{status}"
        );
    }
}

fn server_port(server: &Server) -> u16 {
    server
        .url()
        .rsplit(':')
        .next()
        .expect("a port")
        .parse()
        .expect("a number")
}
