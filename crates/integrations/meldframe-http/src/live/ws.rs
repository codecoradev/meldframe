//! `GET /v1/live/{file}?after={seq}`: one WebSocket is one stream of one file (ADR-0009). The handshake
//! authenticates and subscribes, so a refusal is an HTTP status (401, 429, 503). Then the server sends
//! `subscribed`, the ops after `after` as `event` frames (each names the op's idempotency key), and what the stream
//! queues: more events, ephemeral frames, `heartbeat`, and `resync` when the client fell behind. The client sends
//! `ping` (answered with `pong`) to show it is alive, and after a `resync` it sends `subscribe` (with `sinceSeq` =
//! the marker's `afterSeq`, or without it) on the same socket; `subscribe` is refused before a marker, and never
//! starts before the marker. Ops are submitted over REST or `/v1/ws`, not here.
//!
//! Limits: the handshake is a call like any other (client and principal budgets, the REST in-flight slots).
//! After it, polls, resubscribes and unsubscribes use the live slots (`max_live_in_flight`,
//! `max_live_per_principal`) and the `seen` call of each client frame uses slots of its own, so pings are not
//! starved; a `seen` with no slot is owed and done at the next look. Each client frame costs the principal's
//! budget (a `subscribe` costs `SUBSCRIBE_COST`, charged once it has a slot), except that `seen` comes first,
//! so a refused frame still shows the client is alive. `ws_idle` does not apply: a client must send a JSON
//! `ping` (a browser cannot send a WebSocket-level ping) within the server's `dead_after_ms`, or the timer drops
//! it. A call with no free slot is retried at the next look; a poll that fails or times out closes the socket.
//!
//! The credential that opened the socket ends it (ADR-0022, `crate::bound`): before anything is sent, at every look
//! (the poll), before each frame of a replay or a drain and before each client frame is handled, the socket asks
//! whether its session was revoked or its bearer token expired, and closes with code 4401 and the reason
//! `session_ended` or `token_expired`. A JSON `ping` is not use of the session; any other frame the client sends that
//! parses is.
//!
//! A file that is deleted (ADR-0029) queues one `fileDeleted` frame on its streams; the socket sends it, and then closes with code
//! 4404 and the reason `file_deleted`.

use super::LiveState;
use super::frames::{error, retry_error, text, wire};
use super::held::Held;
use super::hub::{Conn, LiveHub, Opened};
use crate::bound::{Binding, Ended};
use crate::{Reply, Slot, peer, valid_file};
use axum::{
    body::Body,
    extract::{
        FromRequestParts, Path, Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    response::{IntoResponse, Response},
};
use meldframe_host::Principal;
use meldframe_protocol::{ClientMsg, ServerMsg};
use meldframe_stream::{Frame, StreamId};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Frames taken from the stream per blocking call.
const BATCH: usize = 64;

/// What a `subscribe` costs the principal's budget, a ping being 1: it can read the store.
const SUBSCRIBE_COST: u32 = 4;

/// The `after` cursor of a query string: absent is 0, anything but a number is refused.
fn after(query: Option<&str>) -> Option<u64> {
    let found = query
        .into_iter()
        .flat_map(|q| q.split('&'))
        .find_map(|kv| kv.strip_prefix("after="));
    found.map_or(Some(0), |v| v.parse().ok())
}

pub(crate) async fn upgrade(
    State(s): State<Arc<LiveState>>,
    Path(file): Path<String>,
    req: Request<Body>,
) -> Response {
    let hub = s.hub.clone();
    let identity = match s
        .shared
        .page_identity(&peer(&req), req.method(), req.headers())
        .await
    {
        Ok(identity) => identity,
        Err(reply) => return reply.into_response(),
    };
    let bound = Binding::of(&identity);
    let who = identity.into_principal();
    let Some(from) = after(req.uri().query()).filter(|_| valid_file(&file)) else {
        return Reply::bad_request("a file name is 1 to 128 bytes without slashes, control or invisible formatting characters, and after is a sequence number").into_response();
    };
    let (mut parts, _) = req.into_parts();
    let Ok(ws) = WebSocketUpgrade::from_request_parts(&mut parts, &()).await else {
        return Reply::bad_request("not a WebSocket upgrade").into_response();
    };
    // Subscribe before the upgrade, so a refusal (the cap, the store) is a status the client can read.
    let (src, name, w, at) = (hub.source.clone(), file.clone(), who.clone(), hub.now());
    let opened = match s
        .shared
        .blocking(&who, move || src.subscribe(&w, &name, from, at))
        .await
    {
        // The only 503 of `blocking` is the lack of a call place; the handshake names it.
        Err(reply) if reply.status == axum::http::StatusCode::SERVICE_UNAVAILABLE => {
            return Reply::server_busy().into_response();
        }
        Err(reply) => return reply.into_response(),
        Ok(Err(failure)) => return Reply::failure(&failure).into_response(),
        Ok(Ok(opened)) => opened,
    };
    let max = s.shared.max_body;
    ws.max_message_size(max)
        .max_frame_size(max)
        .on_upgrade(move |socket| serve(socket, s, hub, (who, bound), file, opened))
}

struct Session {
    s: Arc<LiveState>,
    hub: Arc<LiveHub>,
    who: Principal,
    file: String,
    id: StreamId,
    /// The `afterSeq` of the last `resync` marker sent and not yet answered by a `subscribe`.
    marker: Option<u64>,
    /// When the client was last heard from, if the `seen` call for it found no slot: done at the next look.
    owed_seen: Option<u64>,
    /// A send to the client did not complete in time (or failed): the closing frame says so.
    unsent: AtomicBool,
    /// What the credential that opened the socket says of it, and the reason it ended the socket, if it did.
    bound: Binding,
    ended: Option<Ended>,
    /// The file was deleted (ADR-0029): the `fileDeleted` frame was sent, and the socket closes with 4404.
    deleted: bool,
}

/// The outcome of a call on the live source.
enum Call<R> {
    Done(R),
    /// No live slot was free: nothing ran, look again later.
    Busy,
    /// It timed out or failed; it may still run, and what it takes is lost to this connection.
    Lost,
}

impl Session {
    /// Send one frame, giving up when the client does not read.
    async fn send(&self, socket: &mut WebSocket, msg: &ServerMsg) -> bool {
        let sent =
            tokio::time::timeout(self.s.shared.ws_send_timeout, socket.send(text(msg))).await;
        let done = matches!(sent, Ok(Ok(())));
        if !done {
            self.unsent.store(true, Ordering::Relaxed);
        }
        done
    }

    /// Run a call on the live source in a live slot; see [`Session::exec`].
    async fn call<R: Send + 'static>(
        &self,
        job: impl FnOnce(&dyn super::LiveSource, &Principal, &str, StreamId, u64) -> R + Send + 'static,
    ) -> Call<R> {
        match self.s.live_slots.take(&self.who) {
            None => Call::Busy,
            Some(slot) => self.exec(slot, job).await.map_or(Call::Lost, Call::Done),
        }
    }

    /// Run `job` on the blocking pool holding `slot` (freed when the job ends, not when this stops waiting),
    /// under the timeout; `None` when it timed out or failed.
    async fn exec<R: Send + 'static>(
        &self,
        slot: Slot,
        job: impl FnOnce(&dyn super::LiveSource, &Principal, &str, StreamId, u64) -> R + Send + 'static,
    ) -> Option<R> {
        let (src, who, file, id, now) = (
            self.hub.source.clone(),
            self.who.clone(),
            self.file.clone(),
            self.id,
            self.hub.now(),
        );
        let run = tokio::task::spawn_blocking(move || {
            let _slot = slot;
            job(&*src, &who, &file, id, now)
        });
        tokio::time::timeout(self.s.shared.timeout, run)
            .await
            .ok()?
            .ok()
    }

    /// The client was heard from at `at`: tell the server, or, with no `seen` slot free, owe it.
    async fn heard(&mut self, at: u64) {
        let Some(slot) = self.s.seen_slots.take(&self.who) else {
            self.owed_seen = Some(self.owed_seen.map_or(at, |o| o.max(at)));
            return;
        };
        if self
            .exec(slot, move |src, who, file, id, _| {
                src.seen(who, file, id, at)
            })
            .await
            .is_some()
        {
            self.owed_seen = None;
        }
    }

    /// The credential's look, between two things the socket sends: false once it has ended the socket (the reason
    /// is in `ended`). It reads one epoch, so it is made before every frame of a replay and every batch of a drain.
    fn alive(&mut self) -> bool {
        self.ended = self.bound.tick(&self.s.shared);
        self.ended.is_none()
    }

    async fn replay(&mut self, socket: &mut WebSocket, ops: Vec<meldframe_host::StoredOp>) -> bool {
        for op in ops {
            if !self.alive() {
                return false;
            }
            let msg = wire(
                &self.file,
                Frame::Durable {
                    seq: op.seq,
                    data: op,
                },
            );
            if !self.send(socket, &msg).await {
                return false;
            }
        }
        true
    }

    /// Send everything the stream has queued; false when the connection should close: the socket is gone,
    /// or a poll was lost (see [`Call::Lost`]).
    async fn drain(&mut self, socket: &mut WebSocket) -> bool {
        loop {
            if !self.alive() {
                return false;
            }
            let got = match self
                .call(|src, who, file, id, now| src.poll(who, file, id, now, BATCH))
                .await
            {
                Call::Done(got) => got,
                Call::Busy => return true,
                Call::Lost => return false,
            };
            let more = got.len() == BATCH;
            for frame in got {
                if !self.alive() {
                    return false;
                }
                if let Frame::Resync { after_seq, .. } = &frame {
                    self.marker = Some(*after_seq);
                }
                let msg = wire(&self.file, frame);
                if !self.send(socket, &msg).await {
                    return false;
                }
                if matches!(msg, ServerMsg::FileDeleted { .. }) {
                    // The last frame of the stream: the file is gone, and nothing more will come for it.
                    self.deleted = true;
                    return false;
                }
            }
            if !more {
                return true;
            }
        }
    }

    /// `subscribe`: restart the stream from the last marker, never from before it.
    async fn resubscribe(
        &mut self,
        socket: &mut WebSocket,
        id: String,
        since_seq: Option<u64>,
    ) -> bool {
        let Some(marker) = self.marker else {
            let why = "send subscribe only after a resync marker";
            return self
                .send(socket, &error(Some(id), "bad_request", why, false))
                .await;
        };
        // A place first, then the charge: a busy server costs the client one frame, not four.
        let Some(slot) = self.s.live_slots.take(&self.who) else {
            let why = "the server is busy: send subscribe again";
            let msg = retry_error(Some(id), "unavailable", why, self.hub.poll_every);
            return self.send(socket, &msg).await;
        };
        if let Err(wait) = self.s.shared.principal_wait(&self.who, SUBSCRIBE_COST - 1) {
            drop(slot);
            let why = "too many subscribes: wait, then send it again";
            let msg = retry_error(Some(id), "rate_limited", why, wait);
            return self.send(socket, &msg).await;
        }
        let from = since_seq.map_or(marker, |s| s.max(marker));
        let (who, again) = (self.who.clone(), self.id);
        let done = self
            .exec(slot, move |src, _, file, _, now| {
                src.resubscribe(&who, file, again, from, now)
            })
            .await;
        let text = match done {
            Some(Ok(Opened { replay, .. })) => {
                self.marker = None;
                let ok = ServerMsg::Subscribed {
                    id,
                    room: self.file.clone(),
                };
                return self.send(socket, &ok).await && self.replay(socket, replay).await;
            }
            None => return false,
            // The stream is gone or the store failed: say so, close, and the client connects again.
            Some(Err(_)) => {
                "the stream could not be restarted: connect again from your last number"
            }
        };
        let _ = self
            .send(socket, &error(Some(id), "unavailable", text, true))
            .await;
        false
    }

    /// One text frame from the client; false when the connection should close.
    async fn client(&mut self, socket: &mut WebSocket, text: &str) -> bool {
        let msg: ClientMsg = match serde_json::from_str(text) {
            Ok(m) => {
                if !matches!(m, ClientMsg::Ping {}) {
                    // A request of the client's own: the session was used. A ping, like the poll, is not.
                    self.bound.used(&self.s.shared);
                }
                m
            }
            Err(_) => {
                let e = error(
                    None,
                    "bad_request",
                    "send a ping or a subscribe message",
                    false,
                );
                return self.send(socket, &e).await;
            }
        };
        if let Some(h) = &self.hub.hook
            && let Some(reply) = h.message(&self.who, &self.file, self.id, &msg)
        {
            return match reply {
                Some(m) => self.send(socket, &m).await,
                None => true,
            };
        }
        match msg {
            ClientMsg::Ping {} => self.send(socket, &ServerMsg::Pong {}).await,
            ClientMsg::Unsubscribe { room } if room == self.file => false,
            ClientMsg::Subscribe {
                id,
                room,
                since_seq,
            } if room == self.file => self.resubscribe(socket, id, since_seq).await,
            other => {
                let why = match other {
                    ClientMsg::Subscribe { .. } | ClientMsg::Unsubscribe { .. } => {
                        "this socket is for the file in its URL"
                    }
                    _ => "send ops over REST or /v1/ws; this socket takes ping and subscribe",
                };
                let id = match other {
                    ClientMsg::Subscribe { id, .. } => Some(id),
                    _ => None,
                };
                self.send(socket, &error(id, "bad_request", why, false))
                    .await
            }
        }
    }

    async fn run(
        &mut self,
        socket: &mut WebSocket,
        conn: &Conn,
        replay: Vec<meldframe_host::StoredOp>,
    ) {
        // The credential first, before anything is sent: a session that is over when the socket opens gets no
        // greeting and no replay.
        if !self.alive() {
            return;
        }
        let hello = ServerMsg::Subscribed {
            id: "connect".into(),
            room: self.file.clone(),
        };
        if !self.send(socket, &hello).await || !self.replay(socket, replay).await {
            return;
        }
        // Up one per limited frame, down one per allowed one, as on /v1/ws.
        let mut limited = 0u32;
        loop {
            // The credential first: a session that ended gets no more frames.
            if !self.alive() {
                return;
            }
            // Register for a wake-up before looking, so an op accepted in between is not missed.
            let wake = conn.data.notified();
            tokio::pin!(wake);
            wake.as_mut().enable();
            if let Some(at) = self.owed_seen {
                self.heard(at).await;
            }
            if !self.drain(socket).await {
                return;
            }
            tokio::select! {
                () = &mut wake => {}
                () = tokio::time::sleep(self.hub.poll_every) => {}
                () = conn.dropped.notified() => return,
                () = self.s.shared.shutdown.triggered() => return,
                got = socket.recv() => {
                    let Some(Ok(msg)) = got else { return };
                    if matches!(msg, Message::Close(_)) {
                        return;
                    }
                    self.ended = self.bound.frame(&self.s.shared);
                    if self.ended.is_some() {
                        return;
                    }
                    // Proof of life first: a frame the budget refuses still shows the client is there.
                    let at = self.hub.now();
                    self.heard(at).await;
                    if self.s.shared.principal_ok(&self.who).is_err() {
                        limited += 1;
                        if limited >= self.s.shared.ws_max_limited {
                            return;
                        }
                        continue;
                    }
                    limited = limited.saturating_sub(1);
                    if let Message::Text(t) = msg
                        && !self.client(socket, t.as_str()).await
                    {
                        return;
                    }
                }
            }
        }
    }
}

/// The close of a stream whose file was deleted: code 4404 (the application range, beside 4401 `session_ended`) and the
/// reason `file_deleted`. The server only closes: what the client does with the close is the client's (the app layer and the
/// shells handle it in slice 2 of ADR-0029), and nothing here stops it connecting to the name again.
fn file_deleted_close() -> Message {
    Message::Close(Some(axum::extract::ws::CloseFrame {
        code: 4404,
        reason: "file_deleted".into(),
    }))
}

async fn serve(
    mut socket: WebSocket,
    s: Arc<LiveState>,
    hub: Arc<LiveHub>,
    caller: (Principal, Binding),
    file: String,
    opened: Opened,
) {
    let (who, bound) = caller;
    let held = Held {
        conn: hub.register(&who, &file, opened.id),
        s: s.clone(),
        hub: hub.clone(),
        who: who.clone(),
        file: file.clone(),
        id: opened.id,
    };
    let mut session = Session {
        s,
        hub,
        who,
        file,
        id: opened.id,
        marker: None,
        owed_seen: None,
        unsent: AtomicBool::new(false),
        bound,
        ended: None,
        deleted: false,
    };
    match &held.conn {
        Some(conn) => session.run(&mut socket, conn, opened.replay).await,
        None => {
            // The timer dropped the stream between the handshake and now: nothing would ever reach it.
            let why = "the stream ended before the socket was ready: connect again";
            let _ = session
                .send(&mut socket, &error(None, "unavailable", why, true))
                .await;
        }
    }
    let slow = session.unsent.load(Ordering::Relaxed);
    let shutdown = &session.s.shared.shutdown;
    let close = match (session.deleted, session.ended) {
        (true, _) => file_deleted_close(),
        (false, ended) => ended.map_or_else(|| shutdown.close_frame(slow), Ended::frame),
    };
    let _ = tokio::time::timeout(session.s.shared.ws_send_timeout, socket.send(close)).await;
}
