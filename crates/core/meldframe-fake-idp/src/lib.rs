//! A stand-in for the identity provider (Gatehouse) for tests and development (ADR-0022, slice 9): discovery, a key
//! set that rotates, `/authorize` (it signs a scripted person in), `/token` (the code grant with PKCE S256 and the
//! refresh grant), `/end-session` with the back-channel logout it delivers, the grant revoke endpoint, and a switch for
//! each failure. The conformance list and the `deps-check` rule that keeps it out of a product come in the last part.
//!
//! [`FakeIdp::start`] listens on `127.0.0.1` and nowhere else, on a port the system picks; the address is not a setting.
//! It signs with two fixed test keys that secure nothing ([`Key`]), which are the fixtures of `meldframe-oidc`. It is a
//! crate of kind `tool` and a library with no binary: "for tests and development" means a dev-dependency of the tests of
//! other crates, nothing in a product depends on it, and no binary of a release build holds it. The tokens it
//! writes are for the rules of `meldframe-oidc` to judge, and its own tests do that: a good token verifies, and each
//! [`Fault`] makes a verifier refuse what it writes, for the rule it is meant to break.
//!
//! End-session is the fake's own design too: it ends the sign-ins of the scripted person, or only the one an
//! `id_token_hint` names (a hint is trusted for its `sid` and not checked for a signature), delivers a back-channel
//! logout token to each ended sign-in's client that has an address, and leaves every refresh token alone.
//!
//! What it models is what the ADR assumes of Gatehouse and could not confirm, so each choice is the fake's and not
//! evidence of what Gatehouse does (M2 S0 confirms them against a running instance): a client that sends `resource`
//! gets a JWT access token for that resource and one that does not gets an opaque token; an authorization response
//! carries `iss`; a request without `openid` is served; a refresh token is used once and replaced; an access token has
//! `typ` `at+jwt` and the claims `sub`, `client_id`, `sid`, `scope` and `jti`, an ID token has `typ` `JWT`; the key set
//! is served with `Cache-Control: public, max-age=3600`. The revoke endpoint is only partly the ADR's: the ADR gives
//! `{user_sub, client_id}` in and `revoked: true|false` out, and the fake adds its path, `client_secret_basic` by a
//! client with `may_revoke_grants`, `401` and `403`, a body of exactly those two members, `415` and `413`.

mod client;
mod endsession;
mod flow;
mod keys;
mod revoke;
mod routes;
mod state;
mod strict;
mod tokens;

pub use client::{ClientError, MAX_REPLY, Reply, request};
pub use keys::Key;
pub use state::{Client, Clock, Delivery, Fault, Person, Settings};

use axum::serve::Listener;
use state::Shared;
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
        Control(self.shared.clone())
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

/// Changes what a running fake does: the switches, the clock skew, the delay, the keys and the person.
#[derive(Debug, Clone)]
pub struct Control(Arc<Shared>);

impl Control {
    /// Turns a switch on or off.
    pub fn set(&self, fault: Fault, on: bool) {
        let mut g = self.0.lock();
        g.faults.retain(|f| *f != fault);
        if on {
            g.faults.push(fault);
        }
    }

    /// Everything back to the start: no switch, no delay, no skew, key `A` alone, and the person of the settings. What
    /// the fake has issued or recorded since stays.
    pub fn reset(&self) {
        let mut g = self.0.lock();
        g.faults.clear();
        g.delay = Duration::ZERO;
        g.skew = 0;
        g.published = vec![Key::A];
        g.signer = Key::A;
        g.person = self.0.settings.person.clone();
    }

    /// Every endpoint waits `delay` before it answers (zero: no wait).
    pub fn slow(&self, delay: Duration) {
        self.0.lock().delay = delay;
    }

    /// The fake's clock runs `secs` ahead of the one it is given (behind when negative), in the times of its tokens.
    pub fn skew(&self, secs: i64) {
        self.0.lock().skew = secs;
    }

    /// Which keys the key set shows. The signing key is not changed.
    pub fn publish(&self, keys: &[Key]) {
        self.0.lock().published = keys.to_vec();
    }

    /// Which key signs from now on. The key set is not changed, so a key that is not published signs tokens that
    /// no one can verify.
    pub fn sign_with(&self, key: Key) {
        self.0.lock().signer = key;
    }

    /// The person `/authorize` signs in, or `None` when the person cancels.
    pub fn person(&self, person: Option<Person>) {
        self.0.lock().person = person;
    }

    /// Posts a logout token for `sub` and `sid` (at least one) to the back-channel address of `client_id`, with the
    /// switches in force, and records how it went. `None` when nothing was tried: no such client, no address, or neither
    /// `sub` nor `sid`.
    pub async fn deliver_logout(
        &self,
        client_id: &str,
        sub: Option<&str>,
        sid: Option<&str>,
    ) -> Option<Delivery> {
        endsession::deliver(&self.0, client_id, sub, sid).await
    }

    /// Every back-channel delivery made so far, in order.
    pub fn deliveries(&self) -> Vec<Delivery> {
        self.0.lock().deliveries.clone()
    }

    /// The clock of the settings, to move it.
    pub fn clock(&self) -> Clock {
        self.0.settings.clock.clone()
    }

    /// An access token as the token endpoint writes it, with the switches in force, without a flow.
    pub fn access_token(
        &self,
        client_id: &str,
        sub: &str,
        scope: &[&str],
        resource: &str,
    ) -> String {
        let scope: Vec<String> = scope.iter().map(|w| (*w).to_owned()).collect();
        self.0
            .access_token(client_id, sub, "sid-direct", &scope, resource)
    }

    /// An ID token as the token endpoint writes it, with the switches in force, without a flow.
    pub fn id_token(&self, client_id: &str, sub: &str, nonce: Option<&str>) -> String {
        self.0
            .id_token(client_id, sub, "sid-direct", nonce, Some("Test Person"))
    }
}
