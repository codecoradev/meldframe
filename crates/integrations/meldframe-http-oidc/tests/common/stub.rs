//! A provider that answers exactly what a test scripts: raw bytes, a hang, a closed connection, a slow trickle. It is the
//! way to make a reply the fake would never write (a body over the limit, a redirect, a content type that is not
//! JSON), and it records every request it was sent.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// A request as the stub read it: the headers have lower-case names.
#[derive(Debug, Clone)]
pub struct Req {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Req {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
    pub fn form(&self) -> HashMap<String, String> {
        serde_urlencoded::from_bytes::<Vec<(String, String)>>(&self.body)
            .expect("a form")
            .into_iter()
            .collect()
    }
}

/// What the stub does with a connection.
pub enum Answer {
    /// Writes these bytes and closes.
    Raw(Vec<u8>),
    /// Writes these bytes one at a time, with this pause after each, then closes.
    Trickle(Vec<u8>, Duration),
    /// Reads the request and says nothing, until the test ends.
    Hang,
    /// Closes the connection with no reply.
    Close,
    /// Waits, then does the other thing.
    After(Duration, Box<Answer>),
    /// Writes the head at once and the body one byte at a time, with this pause after each: each read makes progress,
    /// and only a limit on the whole exchange cuts it off.
    BodyTrickle {
        head: Vec<u8>,
        body: Vec<u8>,
        pause: Duration,
    },
}

pub type Handler = dyn Fn(&Req) -> Answer + Send + Sync;

pub struct Stub {
    pub issuer: String,
    seen: Arc<Mutex<Vec<Req>>>,
    task: JoinHandle<()>,
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Stub {
    pub async fn start(handler: impl Fn(&Req) -> Answer + Send + Sync + 'static) -> Stub {
        Stub::start_with(|_| Box::new(handler)).await
    }

    /// Starts a stub whose handler is made from the address the stub got (a document that names its own issuer).
    pub async fn start_with(make: impl FnOnce(&str) -> Box<Handler>) -> Stub {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        Stub::serve(listener, issuer, None, make)
    }

    /// Starts a stub that speaks TLS with `identity`. `host` is the name the client calls it by (a name the identity's
    /// certificate is for, or not: that is what a test asks); the issuer is `https://<host>:<port>`, and the client
    /// must be told to connect to loopback for that name (`Settings::pin_address`).
    pub async fn start_tls(
        host: &str,
        identity: &super::tls::Identity,
        make: impl FnOnce(&str) -> Box<Handler>,
    ) -> Stub {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let issuer = format!("https://{host}:{}", listener.local_addr().unwrap().port());
        Stub::serve(listener, issuer, Some(identity.acceptor()), make)
    }

    fn serve(
        listener: TcpListener,
        issuer: String,
        tls: Option<tokio_rustls::TlsAcceptor>,
        make: impl FnOnce(&str) -> Box<Handler>,
    ) -> Stub {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let handler: Arc<Handler> = Arc::from(make(&issuer));
        let log = seen.clone();
        let task = tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    return;
                };
                let (handler, log, tls) = (handler.clone(), log.clone(), tls.clone());
                tokio::spawn(async move {
                    match tls {
                        None => connection(tcp, handler, log).await,
                        Some(acceptor) => {
                            // A client that refuses the certificate ends the handshake with an alert: nothing to serve.
                            if let Ok(stream) = acceptor.accept(tcp).await {
                                connection(stream, handler, log).await;
                            }
                        }
                    }
                });
            }
        });
        Stub { issuer, seen, task }
    }

    pub fn requests(&self) -> Vec<Req> {
        self.seen.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    pub fn count_of(&self, path: &str) -> usize {
        self.requests().iter().filter(|r| r.path == path).count()
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.issuer)
    }
}

/// One accepted connection (plain or TLS): reads the request, records it and does what the handler scripts.
async fn connection<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    handler: Arc<Handler>,
    log: Arc<Mutex<Vec<Req>>>,
) {
    let Some(req) = read_request(&mut stream).await else {
        return;
    };
    log.lock().unwrap().push(req.clone());
    let mut answer = handler(&req);
    while let Answer::After(wait, inner) = answer {
        tokio::time::sleep(wait).await;
        answer = *inner;
    }
    match answer {
        Answer::After(..) => unreachable!("taken off above"),
        Answer::BodyTrickle { head, body, pause } => {
            if stream.write_all(&head).await.is_err() {
                return;
            }
            let _ = stream.flush().await;
            for byte in body {
                if stream.write_all(&[byte]).await.is_err() {
                    return;
                }
                let _ = stream.flush().await;
                tokio::time::sleep(pause).await;
            }
        }
        Answer::Raw(bytes) => {
            let _ = stream.write_all(&bytes).await;
            let _ = stream.shutdown().await;
        }
        Answer::Trickle(bytes, pause) => {
            for byte in bytes {
                if stream.write_all(&[byte]).await.is_err() {
                    return;
                }
                let _ = stream.flush().await;
                tokio::time::sleep(pause).await;
            }
        }
        Answer::Hang => tokio::time::sleep(Duration::from_secs(3600)).await,
        Answer::Close => {}
    }
}

async fn read_request<S: AsyncRead + Unpin>(stream: &mut S) -> Option<Req> {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        raw.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = raw[head_end + 4..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Req {
        method,
        path,
        headers,
        body,
    })
}

/// A whole HTTP/1.1 reply with a `Content-Length`: the status, the headers and the body.
pub fn reply(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Answer {
    let mut out = format!("HTTP/1.1 {status} X\r\nConnection: close\r\n").into_bytes();
    for (name, value) in headers {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
    out.extend_from_slice(body);
    Answer::Raw(out)
}

/// A JSON reply with the right `Content-Type`.
pub fn json(status: u16, body: &str) -> Answer {
    reply(
        status,
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )
}

/// A reply of `chunks` as a chunked body, with no `Content-Length`.
pub fn chunked(status: u16, headers: &[(&str, &str)], chunks: &[&[u8]]) -> Answer {
    let mut out =
        format!("HTTP/1.1 {status} X\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n")
            .into_bytes();
    for (name, value) in headers {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(b"\r\n");
    for chunk in chunks {
        out.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"0\r\n\r\n");
    Answer::Raw(out)
}

/// A JSON object text of exactly `len` bytes: a valid object whose one member is padded with spaces after it.
pub fn json_of_len(len: usize) -> String {
    let core = r#"{"a":1}"#;
    assert!(len >= core.len());
    format!("{core}{}", " ".repeat(len - core.len()))
}
