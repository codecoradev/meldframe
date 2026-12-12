//! The listener of the counters: `GET /metrics` and nothing else, on a loopback address, with no credential.
//!
//! It has no credential, so it bounds what a caller can make it do: at most [`Limits::max_connections`] connections at
//! once (the next one is closed as soon as it is accepted), a connection lives at most [`Limits::lifetime`] (a client
//! that sends its request a byte at a time, or never, is cut), and the text is made at most once for every
//! [`Limits::cache`], so a loop of scrapes asks the server for its state, and so takes its one lock, about once in
//! that time and not once for each scrape.

use crate::metrics::{Metrics, Source};
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};
use tokio::time::Sleep;

/// The content type of the Prometheus text format.
const CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

/// What the listener bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Connections open at once; the one over it is closed unanswered.
    pub max_connections: usize,
    /// How long a connection may stay open, from its accept to its close, whatever it sends.
    pub lifetime: Duration,
    /// How long a rendered answer is served again before the server is asked for its state anew.
    pub cache: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_connections: 8,
            lifetime: Duration::from_secs(5),
            cache: Duration::from_secs(1),
        }
    }
}

struct Scrape {
    metrics: Arc<Metrics>,
    source: Source,
    cache: Duration,
    /// The last text and when it was made. The lock is held while the text is made, so callers that arrive meanwhile
    /// wait for that one answer and do not each ask the server.
    last: Mutex<Option<(Instant, String)>>,
}

/// [`serve_with`] with the default [`Limits`].
pub async fn serve(listener: TcpListener, metrics: Arc<Metrics>, source: Source) -> io::Result<()> {
    serve_with(listener, metrics, source, Limits::default()).await
}

/// [`serve`] for a task the host spawns and does not wait for: if the listener ends, which only a failure of its own
/// does, one line at error level says so. The text is fixed and the error's is not repeated.
pub async fn run(listener: TcpListener, metrics: Arc<Metrics>, source: Source) {
    let _ = serve(listener, metrics, source).await;
    tracing::error!(target: "meldframe::metrics", "the metrics listener has ended");
}

/// Serves the counters on `listener` until the task is dropped. The caller binds it (and checked the address with
/// [`crate::parse_listen`]), so a port that is taken is an error at start.
pub async fn serve_with(
    listener: TcpListener,
    metrics: Arc<Metrics>,
    source: Source,
    limits: Limits,
) -> io::Result<()> {
    let state = Arc::new(Scrape {
        metrics,
        source,
        cache: limits.cache,
        last: Mutex::new(None),
    });
    // `get` also answers HEAD with the headers of the GET; the endpoint says so only for GET, so HEAD is refused.
    let app = Router::new()
        .route("/metrics", get(scrape).head(not_allowed))
        .with_state(state);
    let capped = Capped {
        listener,
        slots: Arc::new(Semaphore::new(limits.max_connections)),
        lifetime: limits.lifetime,
    };
    axum::serve(capped, app).await
}

async fn not_allowed() -> Response {
    let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
    response
        .headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static("GET"));
    response
}

async fn scrape(State(s): State<Arc<Scrape>>) -> Response {
    let text = {
        let mut last = s.last.lock().await;
        match last.as_ref() {
            Some((at, text)) if at.elapsed() < s.cache => text.clone(),
            _ => {
                // The source may wait for the lock a write holds, so it is read where waiting blocks no runtime thread.
                let source = s.source.clone();
                let Ok(snapshot) = tokio::task::spawn_blocking(move || source()).await else {
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                };
                let text = s.metrics.render(snapshot);
                *last = Some((Instant::now(), text.clone()));
                text
            }
        }
    };
    let mut response = text.into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(CONTENT_TYPE));
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// A listener that gives out a connection only while one of its slots is free and cuts it at its deadline.
struct Capped {
    listener: TcpListener,
    slots: Arc<Semaphore>,
    lifetime: Duration,
}

impl axum::serve::Listener for Capped {
    type Io = Bounded;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            match self.listener.accept().await {
                Ok((stream, addr)) => match self.slots.clone().try_acquire_owned() {
                    Ok(permit) => {
                        return (Bounded::new(stream, permit, self.lifetime), addr);
                    }
                    // Over the cap: close it at once, and keep the slots for the connections that hold them.
                    Err(_) => drop(stream),
                },
                // A failed accept (no descriptor left, a reset before it was taken) is not the end of the listener.
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}

/// A connection with its slot and its deadline. Past the deadline every read and write fails, which ends the
/// connection and frees the slot.
struct Bounded {
    stream: TcpStream,
    deadline: Pin<Box<Sleep>>,
    _slot: OwnedSemaphorePermit,
}

impl Bounded {
    fn new(stream: TcpStream, slot: OwnedSemaphorePermit, lifetime: Duration) -> Self {
        Bounded {
            stream,
            deadline: Box::pin(tokio::time::sleep(lifetime)),
            _slot: slot,
        }
    }

    fn expired(&mut self, cx: &mut Context<'_>) -> bool {
        self.deadline.as_mut().poll(cx).is_ready()
    }
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "the connection's time is up")
}

impl AsyncRead for Bounded {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.expired(cx) {
            return Poll::Ready(Err(timed_out()));
        }
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Bounded {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.expired(cx) {
            return Poll::Ready(Err(timed_out()));
        }
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if self.expired(cx) {
            return Poll::Ready(Err(timed_out()));
        }
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
