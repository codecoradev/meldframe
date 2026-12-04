//! What a socket holds of the credential that opened it, and when that credential ends it (ADR-0022, slice 3b).
//!
//! A WebSocket authenticates once, at the handshake; without this a revoked session or an expired token would keep
//! its socket for ever. A [`Binding`] is made from the [`Identity`] of the handshake and answers two questions for the
//! socket loops of `/v1/ws` and `/v1/live`: has the token it carries expired, and is the session it carries still
//! current. A socket that has no session and no expiry (a development token) is never ended by it.
//!
//! The session is asked after in two ways. On every frame the client sends, the authority is asked
//! ([`crate::Authenticator::is_current`]), so a revocation whose message was lost, a session that reached its idle or
//! absolute limit and a frame that arrives between two looks of the socket are all caught before the frame is
//! carried out. Between frames the socket looks on its own tick, cheaply: it reads the epoch of the revocation bus
//! (one atomic load) and asks the bus about its session only when the epoch moved. The authority is asked on a tick
//! only when the bus cannot tell ([`Revoked::Unknown`]), at the first look, and every
//! [`crate::Config::session_recheck`] (60 s by default) otherwise, so a session that reaches its idle or absolute
//! limit while its socket is silent keeps the socket for up to that long. The first look is made before anything is
//! sent on `/v1/live` (no greeting and no replay for a session that is already over), and on `/v1/ws` at its first
//! tick, which is at once, or at its first frame. The ticks are `session_poll` on `/v1/ws` and the live poll
//! (`LiveConfig::live_poll`) on `/v1/live`, which also looks before each frame of a replay and of a drain; a
//! `/v1/ws` socket that is inside a call (up to [`crate::Config::timeout`]) makes no look until it returns. The
//! socket then closes with WebSocket code 4401 and the reason `session_ended` or `token_expired`, from which a client
//! knows to sign in again or to reconnect with a fresh token.

use crate::shared::Shared;
use axum::extract::ws::{CloseFrame, Message};
use meldframe_auth::{Identity, Revoked, SessionRef};
use tokio::time::Instant;

/// The WebSocket close code of a credential that has ended (in the application range, 4000 to 4999).
const CLOSE_CODE: u16 = 4401;

/// Why a bound socket ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    /// The sign-in session was revoked, reached a limit, or nobody vouches for it.
    Session,
    /// The bearer token the socket was opened with has expired.
    Token,
}

impl Ended {
    /// The frame that closes the socket.
    pub(crate) fn frame(self) -> Message {
        let reason = match self {
            Ended::Session => "session_ended",
            Ended::Token => "token_expired",
        };
        Message::Close(Some(CloseFrame {
            code: CLOSE_CODE,
            reason: reason.into(),
        }))
    }
}

/// See the module documentation.
#[derive(Debug)]
pub(crate) struct Binding {
    session: Option<SessionRef>,
    expires_at_ms: Option<u64>,
    /// The epoch of the bus at the last look, and the time of the last time the authority was asked (`None` before the
    /// first look, which asks it).
    epoch: u64,
    asked: Option<Instant>,
}

impl Binding {
    pub(crate) fn of(identity: &Identity) -> Self {
        Binding {
            session: identity.session().cloned(),
            expires_at_ms: identity.expires_at_ms(),
            epoch: 0,
            asked: None,
        }
    }

    /// Whether there is anything to look at; a socket with nothing to watch skips its looks.
    pub(crate) fn watching(&self) -> bool {
        self.session.is_some() || self.expires_at_ms.is_some()
    }

    fn expired(&self, s: &Shared) -> bool {
        self.expires_at_ms.is_some_and(|at| s.wall_ms() >= at)
    }

    /// Ask the authority, and note when and at which epoch of the bus: the epoch is read first, so a revocation that
    /// lands during the question moves it and is seen at the next look.
    fn ask(&mut self, s: &Shared) -> Option<Ended> {
        let session = self.session.as_ref()?;
        self.epoch = s.auth().revocations().map_or(0, |b| b.epoch());
        self.asked = Some(Instant::now());
        (!s.auth().is_current(session)).then_some(Ended::Session)
    }

    /// A frame of the client is about to be handled: end the socket if the credential has ended, and before the frame
    /// is carried out. The authority is always asked.
    pub(crate) fn frame(&mut self, s: &Shared) -> Option<Ended> {
        if self.expired(s) {
            return Some(Ended::Token);
        }
        self.ask(s)
    }

    /// The socket's own look, between frames.
    pub(crate) fn tick(&mut self, s: &Shared) -> Option<Ended> {
        if self.expired(s) {
            return Some(Ended::Token);
        }
        let session = self.session.as_ref()?;
        let due = self
            .asked
            .is_none_or(|at| at.elapsed() >= s.session_recheck);
        // The epoch is read before the bus is asked, so a revocation that lands between the two moves it again and is
        // seen at the next look.
        let bus = s.auth().revocations().map(|b| (b, b.epoch()));
        if let Some((bus, now)) = bus.filter(|(_, now)| *now != self.epoch) {
            match bus.since(self.epoch, session) {
                Revoked::Yes => return Some(Ended::Session),
                Revoked::No => self.epoch = now,
                Revoked::Unknown => return self.ask(s),
            }
        }
        if due { self.ask(s) } else { None }
    }

    /// A frame of the client's own that is not a ping reached the socket: the session was used.
    pub(crate) fn used(&self, s: &Shared) {
        if let Some(session) = &self.session {
            s.auth().active(session);
        }
    }
}
