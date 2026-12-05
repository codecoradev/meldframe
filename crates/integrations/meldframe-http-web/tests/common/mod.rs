//! What the tests share: a directory made for each test, a real listener and a raw HTTP/1.1 client.
//!
//! The client writes the bytes it is given and reads until the server closes, so a path that a client library would
//! normalise (`/../x`, a backslash, an escaped slash) reaches the server as it was written.

#![allow(dead_code, reason = "each test file uses part of this module")]

use meldframe_http_web::{Headers, Site};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const SECRET: &str = "TOP-SECRET-OUTSIDE-THE-BUILD";

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// `base/dist` is the build, `base/outside/secret.txt` and `base/dist-secret/secret.txt` are what must never be served.
/// The directory goes when the value is dropped.
pub struct Fixture {
    pub base: PathBuf,
    pub dist: PathBuf,
}

impl Fixture {
    /// A build as Vite lays it out, with the files the tests ask for.
    pub fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let base = std::env::temp_dir().join(format!("mfweb-{}-{n}-{stamp}", std::process::id()));
        let dist = base.join("dist");
        std::fs::create_dir_all(dist.join("assets")).unwrap();
        std::fs::create_dir_all(base.join("outside")).unwrap();
        std::fs::create_dir_all(base.join("dist-secret")).unwrap();
        std::fs::write(base.join("outside/secret.txt"), SECRET).unwrap();
        std::fs::write(base.join("dist-secret/secret.txt"), SECRET).unwrap();
        let fixture = Self { base, dist };
        fixture.write("index.html", INDEX);
        fixture.write("assets/index-AbCd1234.js", "export const a = 1;\n");
        fixture.write("assets/app-WxYz9876.css", "body{margin:0}\n");
        fixture.write("assets/inter-Aa11Bb22.woff2", b"wOF2\0\0\0\0fake font");
        fixture.write("assets/meldframe_wasm_bg-Qw12Er34.wasm", b"\0asm\x01\0\0\0");
        fixture.write("assets/plain.js", "export const plain = 1;\n");
        fixture.write("favicon.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
        fixture.write(".hidden", "dotfile");
        fixture
    }

    pub fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) {
        let path = self.dist.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    pub fn site(&self) -> Site {
        self.site_with(Headers::new(false))
    }

    pub fn site_with(&self, headers: Headers) -> Site {
        Site::open(&self.dist, headers).unwrap()
    }

    pub async fn serve(&self) -> Server {
        Server::start(self.site()).await
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

pub const INDEX: &str = "<!doctype html><html><head><title>Meldframe</title></head><body><div id=\"app\"></div></body></html>\n";

/// A real listener on a free loopback port serving a router; it stops when dropped.
pub struct Server {
    pub addr: std::net::SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl Server {
    pub async fn start(site: Site) -> Self {
        Self::router(site.router()).await
    }

    pub async fn router(app: axum::Router) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self { addr, task }
    }

    /// Sends `bytes` as they are and reads the one answer.
    pub async fn raw(&self, bytes: &[u8]) -> Reply {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        stream.write_all(bytes).await.unwrap();
        let mut out = Vec::new();
        // The server closes after one answer because every request here says `Connection: close`.
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            stream.read_to_end(&mut out),
        )
        .await
        .expect("the server answered in time");
        Reply::parse(&out)
    }

    pub async fn request(&self, method: &str, path: &str, headers: &[(&str, &str)]) -> Reply {
        self.raw(&build(method, path, headers, b"")).await
    }

    pub async fn get(&self, path: &str) -> Reply {
        self.request("GET", path, &[]).await
    }

    pub async fn head(&self, path: &str) -> Reply {
        self.request("HEAD", path, &[]).await
    }

    pub async fn get_with(&self, path: &str, headers: &[(&str, &str)]) -> Reply {
        self.request("GET", path, headers).await
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn build(method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n")
        .into_bytes();
    for (name, value) in headers {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    if !body.is_empty() {
        out.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(body);
    out
}

/// One answer: the status, every header in order (names lower-cased) and the body bytes.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    fn parse(raw: &[u8]) -> Self {
        let split = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .unwrap_or_else(|| panic!("no complete answer: {:?}", String::from_utf8_lossy(raw)));
        let head = std::str::from_utf8(&raw[..split]).expect("an ASCII head");
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap();
        let status = status_line.split(' ').nth(1).unwrap().parse().unwrap();
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':').expect("a header line");
                (name.trim().to_ascii_lowercase(), value.trim().to_string())
            })
            .collect();
        Self {
            status,
            headers,
            body: raw[split + 4..].to_vec(),
        }
    }

    /// The one value of a header, or `None`; a header that appears twice fails the test.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut found = self.headers.iter().filter(|(n, _)| n == name);
        let first = found.next().map(|(_, v)| v.as_str());
        assert!(
            found.next().is_none(),
            "{name} appears twice: {:?}",
            self.headers
        );
        first
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// The four headers of the editor's origin, once each (the fourth only on https).
pub fn assert_headers(reply: &Reply, https: bool, what: &str) {
    assert_eq!(
        reply.header("content-security-policy"),
        Some(meldframe_http_web::CSP),
        "{what}: the policy ({} {:?})",
        reply.status,
        reply.headers
    );
    assert_eq!(
        reply.header("x-content-type-options"),
        Some("nosniff"),
        "{what}: nosniff"
    );
    assert_eq!(
        reply.header("referrer-policy"),
        Some("no-referrer"),
        "{what}: referrer policy"
    );
    let hsts = reply.header("strict-transport-security");
    if https {
        assert_eq!(hsts, Some("max-age=31536000"), "{what}: HSTS on https");
    } else {
        assert_eq!(hsts, None, "{what}: no HSTS on http");
    }
}

pub fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}
