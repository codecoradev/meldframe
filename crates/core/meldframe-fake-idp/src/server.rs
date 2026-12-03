//! The running fake: its listener on loopback and the `Down` switch that closes the connections it has.

use crate::Control;
use crate::routes;
use crate::state::{Fault, Settings, Shared};
use axum::serve::Listener;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// A running fake. It stops when it is dropped.
#[derive(Debug)]
pub struct FakeIdp {
    shared: Arc<Shared>,
    addr: SocketAddr,
    task: JoinHandle<()>,
}

impl FakeIdp {
    /// Starts the fake on loopback, or says why the settings are no good or the port could not be had.
    pub async fn start(settings: Settings) -> std::io::Result<FakeIdp> {
        settings
            .check()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared::new(format!("http://{addr}"), settings));
        let app = routes::router(shared.clone());
        let down_listener = DownListener {
            listener,
            shared: shared.clone(),
        };
        let task = tokio::spawn(async move {
            let _ = axum::serve(down_listener, app).await;
        });
        Ok(FakeIdp { shared, addr, task })
    }

    /// The issuer: `http://127.0.0.1:<port>`, with no trailing slash.
    pub fn issuer(&self) -> &str {
        &self.shared.issuer
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The address of an endpoint path (`"/token"`).
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.shared.issuer)
    }

    /// The handle that changes what the fake does while it runs.
    pub fn control(&self) -> Control {
        Control::new(self.shared.clone())
    }
}

impl Drop for FakeIdp {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The accept loop with the `Down` switch in it: while it is on, a connection is closed as it is accepted, and one that
/// is open already fails its next read or write (see [`DownIo`]).
struct DownListener {
    listener: TcpListener,
    shared: Arc<Shared>,
}

impl Listener for DownListener {
    type Io = DownIo;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (DownIo, SocketAddr) {
        loop {
            match self.listener.accept().await {
                Ok((io, addr)) if !self.shared.lock().has(Fault::Down) => {
                    let shared = self.shared.clone();
                    return (DownIo { io, shared }, addr);
                }
                Ok(_) => {}
                Err(_) => tokio::time::sleep(Duration::from_millis(1)).await,
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

/// A connection that obeys the `Down` switch for as long as it lives: a keep-alive connection that was open before the
/// switch went on is reset at its next read or write, as a provider that went away would reset it.
struct DownIo {
    io: TcpStream,
    shared: Arc<Shared>,
}

impl DownIo {
    fn reset(&self) -> Option<std::io::Error> {
        self.shared
            .lock()
            .has(Fault::Down)
            .then(|| std::io::ErrorKind::ConnectionReset.into())
    }
}

impl AsyncRead for DownIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.reset() {
            Some(error) => Poll::Ready(Err(error)),
            None => Pin::new(&mut self.io).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for DownIo {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.reset() {
            Some(error) => Poll::Ready(Err(error)),
            None => Pin::new(&mut self.io).poll_write(cx, data),
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
