//! A session that ends ends its sockets (ADR-0022, slice 3b): `/v1/ws` and `/v1/live` close with 4401 and
//! `session_ended` within one poll of a revocation, and at the next frame the client sends when the message of the
//! revocation never arrives; a socket opened with a bearer token closes with `token_expired` when the token does; the
//! idle limit of a session is restarted by what a client sends and by nothing the server does. Real sockets, a real
//! `SessionAuthenticator` over a test store, and a wall clock the test moves.

mod http_common;
mod session_world;

use futures_util::SinkExt;
use http_common::{APP, Fake, add};
use meldframe_http::{SessionLookup, SessionRecord};
use session_world::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn a_revoked_session_closes_its_sockets_within_a_poll() {
    for sock in BOTH {
        let e = env(&KNOBS).await;
        let mut ws = by_cookie(&e, sock).await;
        // Nothing is wrong, and the socket stays: no early close, none on its own.
        assert_eq!(closed_within(&mut ws, NOT_YET).await, None, "{sock:?}");
        e.revoke();
        ends(closed_within(&mut ws, A_POLL).await, ENDED);
    }
}

/// Only the sockets of the session that ended: another session of the same person, and an agent's socket, stay.
#[tokio::test]
async fn a_revocation_closes_the_sockets_of_that_session_and_no_others() {
    for sock in BOTH {
        let e = env(&KNOBS).await;
        let other = e.rows.name("sid-other-0123456789");
        e.rows.add(
            other,
            SessionRecord::new("ws_1", "person:per_a", START, START),
        );
        let mut mine = by_cookie(&e, sock).await;
        let cookie = "__Host-mf_sid=sid-other-0123456789";
        let mut theirs = open(e.addr, sock, &[("cookie", cookie), ("origin", APP)])
            .await
            .unwrap();
        let mut agent = by_bearer(&e, sock).await;
        e.revoke();
        ends(closed_within(&mut mine, A_POLL).await, ENDED);
        assert_eq!(closed_within(&mut theirs, NOT_YET).await, None, "{sock:?}");
        assert_eq!(closed_within(&mut agent, NOT_YET).await, None, "{sock:?}");
    }
}

#[tokio::test]
async fn a_revoked_session_opens_no_socket() {
    for sock in BOTH {
        let e = env(&KNOBS).await;
        e.revoke();
        let got = open(e.addr, sock, &page()).await.err().unwrap();
        assert!(got.contains("401"), "{sock:?}: {got}");
    }
}

/// A revocation whose message never arrives: the socket cannot know between frames, and the next frame it receives,
/// of any kind, finds the session over. The frame is not carried out.
#[tokio::test]
async fn when_the_message_is_lost_the_next_frame_closes_the_socket_and_is_not_carried_out() {
    for sock in BOTH {
        let quiet = Knobs {
            quiet: true,
            ..KNOBS
        };
        let e = env(&quiet).await;
        let mut ws = by_cookie(&e, sock).await;
        settle().await;
        e.revoke();
        assert_eq!(
            closed_within(&mut ws, NOT_YET).await,
            None,
            "{sock:?}: it cannot know yet"
        );
        // A frame that would be carried out: an op over `/v1/ws`, a `subscribe` over `/v1/live` (which would be
        // answered, here with a refusal, and a refusal is a carrying out too).
        let frame = match sock {
            Sock::Submit => {
                serde_json::json!({"id": "1", "tool": "paint", "file": "file_a", "ops": [add("k", "a")]})
            }
            Sock::Live => serde_json::json!({"type": "subscribe", "id": "1", "room": "file_a"}),
        };
        ws.send(Message::text(frame.to_string())).await.unwrap();
        let (answers, closed) = frames_until_close(&mut ws, SOON).await;
        ends(closed, ENDED);
        assert!(
            answers.is_empty(),
            "{sock:?}: the frame of a revoked session was answered: {answers:?}"
        );
        assert_eq!(
            e.fake.calls(),
            0,
            "{sock:?}: the frame of a revoked session was carried out"
        );
    }
    // A protocol ping is a frame as well.
    let e = env(&Knobs {
        quiet: true,
        ..KNOBS
    })
    .await;
    let mut ws = by_cookie(&e, Sock::Submit).await;
    settle().await;
    e.revoke();
    ping(&mut ws, Sock::Submit).await;
    ends(closed_within(&mut ws, SOON).await, ENDED);
}

/// With no message and no frame a socket still looks at its session now and then, so a silent one does not outlive it.
#[tokio::test]
async fn a_silent_socket_looks_again_after_a_while_without_a_message() {
    for sock in BOTH {
        let k = Knobs {
            quiet: true,
            recheck: 200,
            ..KNOBS
        };
        let e = env(&k).await;
        let mut ws = by_cookie(&e, sock).await;
        settle().await;
        e.revoke();
        ends(closed_within(&mut ws, SOON).await, ENDED);
    }
}

/// An identity that has a session and an authenticator that says nothing of it: the socket is closed at its first
/// look, because a session nobody vouches for is not one.
#[tokio::test]
async fn a_session_nobody_vouches_for_closes_at_the_first_look() {
    for sock in BOTH {
        let clock = Arc::new(AtomicU64::new(START));
        let k = KNOBS;
        let addr = serve(Arc::new(Mute), http(&clock, &k), Fake::ok()).await;
        // `Mute` accepts any credential; a bearer token is the one this test sends. Nothing is read first: the
        // live socket must not greet, or replay, a session that is already over.
        let mut ws = open_bare(addr, sock, &[("authorization", "Bearer anything-at-all-1")])
            .await
            .unwrap();
        let (frames, closed) = frames_until_close(&mut ws, SOON).await;
        ends(closed, ENDED);
        assert!(
            frames.is_empty(),
            "{sock:?}: sent {frames:?} before closing"
        );
    }
}

/// The bus forgot the revocation (a burst of others pushed it out of its window): it says it cannot tell, and the
/// socket asks the authority instead of taking silence for "still current".
#[tokio::test]
async fn a_window_that_lost_the_revocation_still_ends_the_socket() {
    for sock in BOTH {
        let e = env(&KNOBS).await;
        let mut ws = by_cookie(&e, sock).await;
        settle().await;
        e.revoke();
        e.lose_window();
        ends(closed_within(&mut ws, A_POLL).await, ENDED);
    }
}

#[tokio::test]
async fn a_bearer_socket_closes_with_token_expired_when_its_token_does() {
    for sock in BOTH {
        let e = env(&KNOBS).await;
        e.auth.bearer_exp.store(START + 10_000, SeqCst);
        let mut ws = by_bearer(&e, sock).await;
        assert_eq!(
            closed_within(&mut ws, NOT_YET).await,
            None,
            "{sock:?}: before it expires"
        );
        e.at(START + 9_999);
        assert_eq!(
            closed_within(&mut ws, NOT_YET).await,
            None,
            "{sock:?}: a millisecond before"
        );
        e.at(START + 10_000);
        ends(closed_within(&mut ws, SOON).await, (4401, "token_expired"));
    }
}

#[tokio::test]
async fn a_bearer_socket_with_no_expiry_stays_and_a_session_socket_has_none() {
    for sock in BOTH {
        let e = env(&KNOBS).await;
        let mut agent = by_bearer(&e, sock).await;
        let mut person = by_cookie(&e, sock).await;
        // The dev token has no expiry, and the person's own frame keeps the session.
        e.at(START + 500);
        request(&mut person, sock).await;
        e.at(START + 1_000);
        assert_eq!(closed_within(&mut agent, NOT_YET).await, None, "{sock:?}");
        assert_eq!(closed_within(&mut person, NOT_YET).await, None, "{sock:?}");
    }
}

/// A frame that arrives after the token expired, between two looks of the socket, is not carried out.
#[tokio::test]
async fn a_frame_after_the_expiry_is_not_carried_out() {
    let k = Knobs {
        poll: 60_000,
        ..KNOBS
    };
    let e = env(&k).await;
    e.auth.bearer_exp.store(START + 10_000, SeqCst);
    let mut ws = by_bearer(&e, Sock::Submit).await;
    e.at(START + 10_000);
    let op =
        serde_json::json!({"id": "1", "tool": "paint", "file": "file_a", "ops": [add("k", "a")]});
    ws.send(Message::text(op.to_string())).await.unwrap();
    ends(closed_within(&mut ws, SOON).await, (4401, "token_expired"));
    assert_eq!(e.fake.calls(), 0);
}

/// What restarts the idle limit of a session is a frame the client sent that is work: a ping, the polls of the server
/// and the passing of time are not. The limit here is 1,000 ms of the test clock.
#[tokio::test]
async fn only_what_the_client_sends_restarts_the_idle_limit() {
    for sock in BOTH {
        // Pings and the server's own looks (every 20 ms) do not: at 1,100 the session is over, and a ping finds it.
        let e = env(&KNOBS).await;
        let mut ws = by_cookie(&e, sock).await;
        e.at(START + 900);
        ping(&mut ws, sock).await;
        assert_eq!(
            closed_within(&mut ws, NOT_YET).await,
            None,
            "{sock:?}: 900 is inside the limit"
        );
        assert_eq!(
            e.auth.actives.load(SeqCst),
            0,
            "{sock:?}: a ping or a poll was taken for use"
        );
        e.at(START + 1_100);
        ping(&mut ws, sock).await;
        ends(closed_within(&mut ws, SOON).await, ENDED);

        // A request does: used at 900, the session is alive at 1,800 and over at 1,900.
        let e = env(&KNOBS).await;
        let mut ws = by_cookie(&e, sock).await;
        e.at(START + 900);
        request(&mut ws, sock).await;
        assert_eq!(e.auth.actives.load(SeqCst), 1, "{sock:?}");
        e.at(START + 1_800);
        ping(&mut ws, sock).await;
        assert_eq!(
            closed_within(&mut ws, NOT_YET).await,
            None,
            "{sock:?}: restarted at 900"
        );
        e.at(START + 1_900);
        ping(&mut ws, sock).await;
        ends(closed_within(&mut ws, SOON).await, ENDED);
    }
}

/// A frame that is no request does not keep a session alive: text that is no message (and, over `/v1/ws`, a binary
/// frame) is answered and is not use. Otherwise a client could hold a session to its absolute limit by sending junk.
#[tokio::test]
async fn junk_does_not_restart_the_idle_limit() {
    for sock in BOTH {
        let e = env(&KNOBS).await;
        let mut ws = by_cookie(&e, sock).await;
        e.at(START + 900);
        junk(&mut ws, sock).await;
        assert_eq!(e.auth.actives.load(SeqCst), 0, "{sock:?}: junk was use");
        e.at(START + 1_100);
        ping(&mut ws, sock).await;
        ends(closed_within(&mut ws, SOON).await, ENDED);
    }
}
