//! A small HTTP/1.1 client for loopback `http` and nothing else.
//!
//! It is the way the tests of the fake talk to it, and what the fake calls out with when it calls out at all. One
//! request on one connection (`Connection: close`), no redirect followed, a reply read to a limit, a time limit on the
//! whole exchange. It speaks no TLS: a target that is not `http` on loopback is refused before any connection, so the
//! fake can never be made to call elsewhere.

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// The most a reply may hold, head and body.
pub const MAX_REPLY: usize = 64 * 1024;

/// A reply: the status, the headers (names in lower case) and the body.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        let found = self.headers.iter().find(|(n, _)| *n == name);
        found.map(|(_, v)| v.as_str())
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    /// The body as JSON, or `Null` when it is not.
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

/// Why a request got no reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientError {
    /// Not `http` on `localhost`, `127.0.0.1` or `[::1]` with a port.
    NotLoopback,
    /// The connection or the exchange did not finish in time.
    Timeout,
    /// The connection failed or was closed before a whole reply.
    Io,
    /// The reply was not HTTP, or was over [`MAX_REPLY`].
    BadReply,
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ClientError::NotLoopback => "the target is not http on loopback",
            ClientError::Timeout => "the exchange timed out",
            ClientError::Io => "the connection failed",
            ClientError::BadReply => "the reply is not a good HTTP reply",
        })
    }
}

impl std::error::Error for ClientError {}

/// The address and the path of `http://host:port/path` when the host is loopback and the port is there.
pub(crate) fn loopback_target(url: &str) -> Option<(SocketAddr, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let (host, port) = authority.rsplit_once(':')?;
    let ip = match host {
        "localhost" | "127.0.0.1" => Ipv4Addr::LOCALHOST.into(),
        "[::1]" => Ipv6Addr::LOCALHOST.into(),
        _ => return None,
    };
    let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
    let ok = |b: u8| (0x21..=0x7e).contains(&b);
    let path = if path.is_empty() { "/" } else { path };
    (path.bytes().all(ok) && !path.starts_with('?'))
        .then(|| (SocketAddr::new(ip, port), path.to_owned()))
}

/// One request. `limit` bounds the whole exchange.
pub async fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    limit: Duration,
) -> Result<Reply, ClientError> {
    let (addr, path) = loopback_target(url).ok_or(ClientError::NotLoopback)?;
    tokio::time::timeout(limit, exchange(method, addr, &path, headers, body))
        .await
        .map_err(|_| ClientError::Timeout)?
}

async fn exchange(
    method: &str,
    addr: SocketAddr,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<Reply, ClientError> {
    let mut stream = TcpStream::connect(addr)
        .await
        .map_err(|_| ClientError::Io)?;
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    stream
        .write_all(head.as_bytes())
        .await
        .map_err(|_| ClientError::Io)?;
    stream.write_all(body).await.map_err(|_| ClientError::Io)?;
    let mut raw = Vec::new();
    let read = (&mut stream)
        .take(MAX_REPLY as u64 + 1)
        .read_to_end(&mut raw)
        .await;
    if read.is_err() || raw.is_empty() {
        return Err(ClientError::Io);
    }
    if raw.len() > MAX_REPLY {
        return Err(ClientError::BadReply);
    }
    parse(&raw).ok_or(ClientError::BadReply)
}

fn parse(raw: &[u8]) -> Option<Reply> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let status = lines
        .next()?
        .strip_prefix("HTTP/1.1 ")?
        .get(..3)?
        .parse()
        .ok()?;
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let body = &raw[end + 4..];
    let chunked = headers
        .iter()
        .any(|(n, v)| n == "transfer-encoding" && v.eq_ignore_ascii_case("chunked"));
    let body = if chunked {
        dechunk(body)?
    } else {
        body.to_vec()
    };
    Some(Reply {
        status,
        headers,
        body,
    })
}

fn dechunk(mut rest: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size =
            usize::from_str_radix(std::str::from_utf8(&rest[..line_end]).ok()?.trim(), 16).ok()?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            return Some(out);
        }
        out.extend_from_slice(rest.get(..size)?);
        rest = rest.get(size + 2..)?;
    }
}
