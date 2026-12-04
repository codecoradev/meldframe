//! WebSocket: `GET /v1/ws`; each text frame is `{"id", "tool", "file", "ops"}` and is answered by one
//! frame `{"id", "status", "accepted" | "error"}`, the body of the REST reply plus the status.

use crate::{
    auth::Via,
    bound::{Binding, Ended},
    reply::Reply,
    rest::peer,
    shared::Shared,
    wire::WireOp,
};
use axum::{
    body::Body,
    extract::{
        FromRequestParts, Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use meldframe_host::Principal;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    id: String,
    tool: String,
    file: String,
    ops: Vec<WireOp>,
}

pub(crate) async fn upgrade(State(s): State<Arc<Shared>>, req: Request<Body>) -> Response {
    let headers: HeaderMap = req.headers().clone();
    let who = match s.client_ok(&peer(&req)) {
        Ok(()) => s.identify(Via::Any(req.method()), &headers).await,
        Err(refused) => Err(refused),
    };
    let (who, bound) = match who {
        Ok(identity) => (identity.principal().clone(), Binding::of(&identity)),
        Err(reply) => return reply.into_response(),
    };
    let (mut parts, _) = req.into_parts();
    let Ok(ws) = WebSocketUpgrade::from_request_parts(&mut parts, &()).await else {
        return Reply::bad_request("not a WebSocket upgrade").into_response();
    };
    let max = s.max_body;
    ws.max_message_size(max)
        .max_frame_size(max)
        .on_upgrade(move |socket| serve(socket, s, who, bound))
}

fn encode(id: Option<&str>, reply: &Reply) -> Message {
    let mut v = reply.body.clone();
    if let Value::Object(m) = &mut v {
        m.insert("id".into(), id.map_or(Value::Null, Value::from));
        m.insert("status".into(), reply.status.as_u16().into());
    }
    Message::text(v.to_string())
}

/// Send one frame, giving up (and so dropping the connection) when the client does not read.
async fn send(socket: &mut WebSocket, s: &Shared, msg: Message) -> bool {
    matches!(
        tokio::time::timeout(s.ws_send_timeout, socket.send(msg)).await,
        Ok(Ok(()))
    )
}

async fn serve(mut socket: WebSocket, s: Arc<Shared>, who: Principal, mut bound: Binding) {
    // Up one per limited frame or ping, down one per allowed frame; the connection closes at the maximum.
    let mut limited = 0u32;
    // A reply did not reach the client in time: the closing frame says so.
    let mut slow = false;
    // The credential that opened the socket ended it: the closing frame says which.
    let mut ended = None;
    // Pings and pongs do not move the idle deadline: only frames that carry work do.
    let mut deadline = tokio::time::Instant::now() + s.ws_idle;
    // The socket looks at its credential on this tick (the first at once), and again before every frame it handles.
    let mut look = tokio::time::interval(s.session_poll.max(Duration::from_millis(1)));
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let got = tokio::select! {
            got = tokio::time::timeout_at(deadline, socket.recv()) => got,
            () = s.shutdown.triggered() => break,
            _ = look.tick(), if bound.watching() => {
                ended = bound.tick(&s);
                if ended.is_some() {
                    break;
                }
                continue;
            }
        };
        let msg = match got {
            Ok(Some(Ok(msg))) => msg,
            Ok(_) => return,
            Err(_) => break,
        };
        // Before the frame is carried out, ping or not: a credential that has ended gets nothing more done.
        if !matches!(msg, Message::Close(_)) {
            ended = bound.frame(&s);
            if ended.is_some() {
                break;
            }
        }
        let (id, reply) = match msg {
            Message::Close(_) => return,
            Message::Ping(_) | Message::Pong(_) => {
                if s.principal_ok(&who).is_err() {
                    limited += 1;
                    if limited >= s.ws_max_limited {
                        break;
                    }
                }
                continue;
            }
            other => {
                deadline = tokio::time::Instant::now() + s.ws_idle;
                match s.principal_ok(&who) {
                    Err(refused) => {
                        limited += 1;
                        (None, refused)
                    }
                    Ok(()) => {
                        limited = limited.saturating_sub(1);
                        let answer = handle(&s, &who, other).await;
                        // A request of the client's own restarts the idle limit of its session: a frame the
                        // budget refused, and text that is no request, do not (as on /v1/live).
                        if answer.0.is_some() {
                            bound.used(&s);
                        }
                        answer
                    }
                }
            }
        };
        if !send(&mut socket, &s, encode(id.as_deref(), &reply)).await {
            slow = true;
            break;
        }
        if limited >= s.ws_max_limited {
            break;
        }
    }
    let close = ended.map_or_else(|| s.shutdown.close_frame(slow), Ended::frame);
    let _ = send(&mut socket, &s, close).await;
}

async fn handle(s: &Shared, who: &Principal, msg: Message) -> (Option<String>, Reply) {
    let Message::Text(text) = msg else {
        return (None, Reply::bad_request("send JSON text frames"));
    };
    if text.len() > s.max_body {
        return (None, Reply::too_large(s.max_body));
    }
    match serde_json::from_str::<Frame>(text.as_str()) {
        Err(_) => (
            None,
            Reply::bad_request(
                "a frame is {\"id\", \"tool\", \"file\", \"ops\": [{\"key\", \"command\"}]}",
            ),
        ),
        Ok(f) => {
            let reply = s.submit(who.clone(), f.tool, f.file, f.ops).await;
            (Some(f.id), reply)
        }
    }
}
