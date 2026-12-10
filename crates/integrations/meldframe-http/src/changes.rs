//! `GET /v1/files/{file}/changes?after=N`: one page of the ops after number `N`, for a client that cannot keep the live socket open.
//!
//! It is the polling fallback of the browser client (E8.4.2). It answers a [`ChangesPage`]: the ops in order as the
//! live socket's `event` frames carry them, the head of the file and whether more follow.
//!
//! It is a read of the log and nothing else: no stream is opened, nothing is held between two calls, and the client's number
//! (the number of the last op it applied) is the only state, so a server that restarts or a second server loses nothing. The
//! `after` query is required (the client always says where it is; a missing one is refused rather than read as 0, which would
//! send the whole log), a number of at most 20 digits, and no other query is taken. The route builds on `meldframe-http` as the
//! snapshot's does: the same authenticator, per-address and per-principal budgets and in-flight slots through [`Shared`], the
//! workspace from the token (another workspace's file looks like one that does not exist), and one call of the budget for a page.

use crate::snapshot::not_found;
use crate::{Failure, Reply, Shared, peer, valid_file};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use meldframe_host::{Principal, REPLAY_PAGE, Refusal, Store, StoreError};
use meldframe_protocol::{Change, ChangesPage, ChangesResync};
use std::sync::Arc;

/// The most ops one answer holds: a page of the store, the size the live replay reads at a time.
pub const PAGE: usize = REPLAY_PAGE;

/// The page of changes after `after` for the file whose log is `id` in `store`. `None` when the file has no ops and `after` is 0
/// (it does not exist: nothing is written for a name that was only read). An `after` past the head, an empty file's included, is
/// answered with the marker the live socket sends such a client and no op, so a page that held a number the file has lost (an
/// empty or restored file) resyncs and does not sit on stale content, and so does an `after` below the store's `seq_floor` (a file
/// made again after a delete, ADR-0029); a page that stops before the head says `more`.
pub fn changes_of<S: Store>(
    store: &S,
    id: &str,
    after: u64,
) -> Result<Option<ChangesPage>, StoreError> {
    let head = store.latest_seq(id)?;
    let floor = store.seq_floor(id)?;
    if head == 0 && after == 0 {
        return Ok(None);
    }
    // A number below the floor is one of a file that was deleted and made again under the same name (ADR-0029), whose ops
    // would not continue what the caller holds; the marker is at the floor, the first number this file can replay from.
    if after > head || after < floor {
        let at = if after > head { head } else { floor };
        return Ok(Some(ChangesPage {
            seq: head,
            events: Vec::new(),
            more: false,
            resync: Some(ChangesResync {
                after_seq: at,
                latest_seq: head,
            }),
        }));
    }
    let events: Vec<Change> = store
        .ops_after(id, after, PAGE)?
        .into_iter()
        .filter(|op| op.seq <= head)
        .map(|op| Change {
            seq: op.seq,
            actor: op.actor,
            key: op.key,
            command: op.command,
        })
        .collect();
    let more = events.last().is_some_and(|last| last.seq < head);
    Ok(Some(ChangesPage {
        seq: head,
        events,
        more,
        resync: None,
    }))
}

/// Read access to the changes of a file. The server implements it with [`changes_of`] on the store of the principal's workspace's file, with no room opened.
/// The implementation blocks, so the route calls it from `spawn_blocking` under the call's slot. `None` is a file that does not
/// exist in the principal's workspace.
pub trait Changes: Send + Sync {
    fn changes(
        &self,
        who: &Principal,
        file: &str,
        after: u64,
    ) -> Result<Option<ChangesPage>, Failure>;
}

struct Routed {
    shared: Arc<Shared>,
    source: Arc<dyn Changes>,
}

/// Adds `GET /v1/files/{file}/changes` to the routes of a `Shared`.
pub fn routes(shared: Arc<Shared>, source: Arc<dyn Changes>) -> Router {
    Router::new()
        .route("/v1/files/{file}/changes", get(changes))
        .with_state(Arc::new(Routed { shared, source }))
}

/// The `after` of a query that is exactly `after=<digits>`: no other member, none repeated, no sign, no leading zero, at most 20 digits (a number
/// that does not fit a `u64` is refused, not clamped).
fn after_of(query: Option<&str>) -> Option<u64> {
    let digits = query?.strip_prefix("after=")?;
    let plain = !digits.is_empty()
        && digits.len() <= 20
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'));
    if !plain {
        return None;
    }
    digits.parse().ok()
}

fn invalid(reason: &str) -> Response {
    Reply::failure(&Failure::Refused(Refusal::Invalid {
        reason: reason.into(),
    }))
    .into_response()
}

async fn changes(
    State(s): State<Arc<Routed>>,
    Path(file): Path<String>,
    req: Request<Body>,
) -> Response {
    let who = match s
        .shared
        .page_caller(&peer(&req), req.method(), req.headers())
        .await
    {
        Ok(who) => who,
        Err(reply) => return reply.into_response(),
    };
    if !valid_file(&file) {
        return invalid(
            "a file name is 1 to 128 bytes without slashes, control or invisible formatting characters",
        );
    }
    let Some(after) = after_of(req.uri().query()) else {
        return invalid("the query is exactly after=<the last number applied>");
    };
    let (routed, who2) = (s.clone(), who.clone());
    let done = s
        .shared
        .blocking(&who, move || routed.source.changes(&who2, &file, after))
        .await;
    match done {
        Err(reply) => reply.into_response(),
        Ok(Err(failure)) => {
            if let Failure::Unavailable(why) | Failure::Permanent(why) = &failure {
                eprintln!("meldframe-http changes: unavailable: {why:?}");
            }
            Reply::failure(&failure).into_response()
        }
        Ok(Ok(None)) => no_store(not_found()),
        Ok(Ok(Some(page))) => no_store((StatusCode::OK, Json(page)).into_response()),
    }
}

/// The head of a file changes with every op, so no cache keeps an answer.
fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use super::after_of;

    #[test]
    fn the_query_is_exactly_after_and_a_number() {
        assert_eq!(after_of(Some("after=0")), Some(0));
        assert_eq!(after_of(Some("after=12")), Some(12));
        assert_eq!(after_of(Some("after=18446744073709551615")), Some(u64::MAX));
        for bad in [
            None,
            Some(""),
            Some("after="),
            Some("after=-1"),
            Some("after=+1"),
            Some("after=1.5"),
            Some("after=0x10"),
            Some("after=18446744073709551616"),
            Some("after=00000000000000000001"),
            Some("after=1&after=2"),
            Some("after=1&x=2"),
            Some("x=2&after=1"),
            Some("limit=3"),
            Some("AFTER=1"),
        ] {
            assert_eq!(after_of(bad), None, "{bad:?}");
        }
    }
}
