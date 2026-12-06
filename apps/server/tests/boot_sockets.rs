//! ADR-0022, slice 13a: every way a session or a grant ends closes the sockets it opened, through the assembly the real
//! binary has. The tests of slices 3b and 16a hold that for authenticators they built themselves; this holds that
//! `meldframe-identity-wire` joined the pieces on one bus: a sign-in route that told another bus, a resolver that was not
//! bound to the live grants, or a `Chain` that sent a grant's reference to the sessions would each leave a socket open
//! while its person or agent was gone, and each is a case below that fails.
//!
//! The sockets are the two a client has, `/v1/ws` (the submit socket) and `/v1/live/{file}`, opened the way a page opens
//! them (the session cookie and the page's `Origin`) and the way an agent does (the bearer token). The server polls every
//! 250 ms, so a close that does not come in three seconds is a close that is not coming.

mod boot_world;
mod mcp_common;
mod server_process;

use boot_world::*;
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest, http::HeaderName};

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const PATHS: [&str; 2] = ["/v1/ws", "/v1/live/file_sockets"];
/// Longer than the server's poll of 250 ms by a margin for a loaded machine.
const WITHIN: Duration = Duration::from_secs(3);
const NOT_YET: Duration = Duration::from_millis(700);
const ENDED: (u16, &str) = (4401, "session_ended");

async fn open(w: &Up, path: &str, headers: &[(&str, &str)]) -> Result<Ws, String> {
    let url = format!("ws{}{path}", w.origin.trim_start_matches("http"));
    let mut req = url.into_client_request().unwrap();
    for (name, value) in headers {
        req.headers_mut()
            .insert(HeaderName::try_from(*name).unwrap(), value.parse().unwrap());
    }
    let (mut ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .map_err(|e| e.to_string())?;
    if path.starts_with("/v1/live") {
        // The live socket greets first.
        let Some(Ok(Message::Text(hello))) = ws.next().await else {
            return Err("no greeting".into());
        };
        assert!(hello.as_str().contains("subscribed"), "{hello}");
    }
    Ok(ws)
}

/// Both sockets of a signed-in page.
async fn by_cookie(w: &Up, cookie: &str) -> Vec<Ws> {
    let mut sockets = Vec::new();
    for path in PATHS {
        let headers = [("cookie", cookie), ("origin", w.origin.as_str())];
        sockets.push(open(w, path, &headers).await.expect("a signed-in page"));
    }
    sockets
}

/// The close frame within `wait`: its code and reason, or `None` when the server sent none.
async fn closed_within(ws: &mut Ws, wait: Duration) -> Option<(u16, String)> {
    let end = tokio::time::Instant::now() + wait;
    loop {
        match tokio::time::timeout_at(end, ws.next()).await {
            Err(_) => return None,
            Ok(Some(Ok(Message::Close(Some(f))))) => {
                return Some((f.code.into(), f.reason.to_string()));
            }
            Ok(Some(Ok(Message::Close(None))) | None | Some(Err(_))) => {
                return Some((0, "closed with no frame".into()));
            }
            Ok(Some(Ok(_))) => {}
        }
    }
}

async fn all_end(sockets: &mut [Ws], what: &str) {
    for (ws, path) in sockets.iter_mut().zip(PATHS) {
        assert_eq!(
            closed_within(ws, WITHIN).await,
            Some((ENDED.0, ENDED.1.to_owned())),
            "{what}: {path} stayed open"
        );
    }
}

async fn all_stay(sockets: &mut [Ws], what: &str) {
    for (ws, path) in sockets.iter_mut().zip(PATHS) {
        assert_eq!(closed_within(ws, NOT_YET).await, None, "{what}: {path}");
    }
}

#[tokio::test]
async fn a_sign_out_closes_the_sockets_of_that_session_and_no_others() {
    let w = up(&[], false).await;
    let (mine, theirs) = (w.sign_in().await, w.sign_in().await);
    let mut a = by_cookie(&w, &mine).await;
    let mut b = by_cookie(&w, &theirs).await;
    all_stay(&mut a, "before the sign-out").await;

    let (status, _) = w.page("POST", "/v1/session/logout", &mine, None).await;
    assert_eq!(status, 204);

    all_end(&mut a, "a sign-out").await;
    all_stay(&mut b, "another session of the person").await;
}

#[tokio::test]
async fn a_back_channel_logout_closes_every_socket_of_the_person() {
    let w = up(&[], false).await;
    let (one, two) = (w.sign_in().await, w.sign_in().await);
    let mut a = by_cookie(&w, &one).await;
    let mut b = by_cookie(&w, &two).await;

    let delivery = w
        .idp
        .control()
        .deliver_logout(WEB, Some("gh_person_1"), None)
        .await;
    assert_eq!(delivery.unwrap().status, Some(200));

    all_end(&mut a, "a back-channel logout").await;
    all_end(&mut b, "a back-channel logout").await;
}

/// The grant of the agent's token, approved with every tier: its id.
async fn approved_grant(w: &Up, cookie: &str, token: &str) -> String {
    let ask = http()
        .post(w.url("/mcp"))
        .bearer_auth(token)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(ask.status(), 403, "the grant waits for a person");
    let (_, list) = w.page("GET", "/v1/grants", cookie, None).await;
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    let cap = Some(json!({"cap": ["read", "change", "delete"]}));
    let (status, _) = w
        .page("POST", &format!("/v1/grants/{id}/approve"), cookie, cap)
        .await;
    assert_eq!(status, 200);
    id
}

async fn by_bearer(w: &Up, token: &str) -> Vec<Ws> {
    let header = format!("Bearer {token}");
    let mut sockets = Vec::new();
    for path in PATHS {
        sockets.push(
            open(w, path, &[("authorization", &header)])
                .await
                .expect("an approved agent"),
        );
    }
    sockets
}

#[tokio::test]
async fn revoking_a_grant_closes_its_sockets_and_allowing_it_again_opens_no_old_one() {
    let w = up(&[], false).await;
    let cookie = w.sign_in().await;
    let token = w.token();
    let id = approved_grant(&w, &cookie, &token).await;

    let mut agent = by_bearer(&w, &token).await;
    // The person's own sockets are not the agent's: a revoke of the grant leaves them.
    let mut person = by_cookie(&w, &cookie).await;
    all_stay(&mut agent, "before the revoke").await;

    let (status, body) = w
        .page("DELETE", &format!("/v1/grants/{id}"), &cookie, None)
        .await;
    assert_eq!(status, 204, "{body}");
    all_end(&mut agent, "a revoke").await;
    all_stay(&mut person, "the person of the grant").await;

    // Revoked, the token is refused at the door: a new socket does not open.
    let header = format!("Bearer {token}");
    for path in PATHS {
        let again = open(&w, path, &[("authorization", &header)]).await;
        assert!(again.is_err(), "{path} opened for a revoked grant");
    }

    // Allowed again, a token from before it (or within a minute of it) is still no grant: nothing opens, so nothing is
    // left open that a close would have to reach.
    let (status, body): (u16, Value) = w
        .page(
            "POST",
            &format!("/v1/grants/{id}/allow-again"),
            &cookie,
            Some(json!({"cap": ["read", "change"]})),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let fresh = w.token();
    let header = format!("Bearer {fresh}");
    for path in PATHS {
        let again = open(&w, path, &[("authorization", &header)]).await;
        assert!(again.is_err(), "{path} opened for a token of the leeway");
    }
}
