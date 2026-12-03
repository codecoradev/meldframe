//! The cookie and `Origin` rules at the routes (ADR-0022, slice 4): a request that authenticates by cookie and
//! changes something, or opens a socket, must come from the page of the server; an agent's request, with a bearer
//! token and no `Origin`, is not held to that. REST, `/v1/ws` and `/mcp` here; the other routes are in
//! `auth_origin_satellites.rs`. No cookie is minted in this slice: the authenticator of the tests knows one.

mod http_common;
mod origin_table;

use axum::{
    Router,
    body::Body,
    http::{HeaderName, Request},
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use http_common::{APP, COOKIE, EVIL, Fake, Jar, add, body, config, json, with_page};
use meldframe_http::mcp::McpConfig;
use meldframe_http::{Authenticator, Config, router, router_with_mcp_config};
use meldframe_server::{Server, SharedServer};
use origin_table::table;
use std::sync::Arc;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
use tower::ServiceExt;

type Headers<'a> = &'a [(&'a str, &'a str)];

fn rest(headers: Headers<'_>) -> Request<Body> {
    let mut r =
        Request::post("/v1/files/file_a/tools/paint").header("content-type", "application/json");
    for (name, value) in headers {
        r = r.header(*name, *value);
    }
    Request::from_parts(
        r.body(()).unwrap().into_parts().0,
        Body::from(body(vec![add("k", "a")])),
    )
}

async fn answer(res: Response) -> (u16, String) {
    let (status, v) = json(res).await;
    (status, v["error"]["code"].as_str().unwrap_or("").to_owned())
}

#[tokio::test]
async fn rest_judges_a_cookie_by_origin_and_a_bearer_by_its_header() {
    for (name, headers, (status, code, asked)) in table() {
        let (jar, fake) = (Jar::new(), Fake::ok());
        let res = router(jar.clone(), fake.clone(), with_page())
            .oneshot(rest(&headers))
            .await
            .unwrap();
        assert_eq!(answer(res).await, (status, code.to_owned()), "{name}");
        assert_eq!(
            jar.asked(),
            asked,
            "{name}: what the authenticator was asked"
        );
        assert_eq!(fake.calls(), usize::from(status == 200), "{name}: a write");
    }
}

/// With no public origin configured there is no cookie name to look for: no cookie is a credential, from any
/// page, and a bearer token works as before.
#[tokio::test]
async fn without_a_public_origin_no_cookie_is_accepted() {
    for headers in [
        vec![("cookie", COOKIE), ("origin", APP)],
        vec![("cookie", COOKIE), ("sec-fetch-site", "same-origin")],
    ] {
        let jar = Jar::new();
        let res = router(jar.clone(), Fake::ok(), config())
            .oneshot(rest(&headers))
            .await
            .unwrap();
        assert_eq!(answer(res).await, (401, "unauthenticated".to_owned()));
        assert!(jar.asked().is_empty());
    }
    let res = router(Jar::new(), Fake::ok(), config())
        .oneshot(rest(&[("authorization", "Bearer dev-token-alpha-1")]))
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
}

/// On a development page, plain http on a loopback name, the cookie has its plain name and the `__Host-` one is only
/// another cookie.
#[tokio::test]
async fn a_loopback_page_reads_the_plain_cookie_name() {
    let dev = || Config {
        public_origin: Some(meldframe_http::PublicOrigin::parse("http://localhost:5173").unwrap()),
        ..config()
    };
    let ask = |cookie: &'static str, origin: &'static str| {
        let jar = Jar::new();
        let req = rest(&[("cookie", cookie), ("origin", origin)]);
        async move {
            router(jar, Fake::ok(), dev())
                .oneshot(req)
                .await
                .unwrap()
                .status()
                .as_u16()
        }
    };
    assert_eq!(
        ask("mf_sid=sid-alpha-0123456789", "http://localhost:5173").await,
        200
    );
    assert_eq!(
        ask("mf_sid=sid-alpha-0123456789", "http://localhost:5174").await,
        403
    );
    assert_eq!(
        ask(
            "__Host-mf_sid=sid-alpha-0123456789",
            "http://localhost:5173"
        )
        .await,
        401
    );
}

fn mcp_app(auth: Arc<dyn Authenticator>) -> Router {
    let reader = Arc::new(SharedServer::new(Server::assemble()));
    router_with_mcp_config(auth, Fake::ok(), reader, with_page(), McpConfig::default())
}

fn mcp_post(headers: Headers<'_>) -> Request<Body> {
    let mut r = Request::post("/mcp")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    for (name, value) in headers {
        r = r.header(*name, *value);
    }
    r.body(Body::from("{}")).unwrap()
}

/// `/mcp` takes agents' bearer tokens only: a session cookie is no credential there, from the page or from anywhere,
/// and the browser check is not what refuses it. A bearer reaches MCP whatever else the request carries.
#[tokio::test]
async fn mcp_never_accepts_the_cookie() {
    for (name, headers) in [
        (
            "cookie from the page",
            vec![("cookie", COOKIE), ("origin", APP)],
        ),
        (
            "cookie from another site",
            vec![("cookie", COOKIE), ("origin", EVIL)],
        ),
        (
            "cookie with the metadata",
            vec![("cookie", COOKIE), ("sec-fetch-site", "same-origin")],
        ),
        ("cookie alone", vec![("cookie", COOKIE)]),
    ] {
        let jar = Jar::new();
        let res = mcp_app(jar.clone())
            .oneshot(mcp_post(&headers))
            .await
            .unwrap();
        assert_eq!(
            answer(res).await,
            (401, "unauthenticated".to_owned()),
            "{name}"
        );
        assert!(
            jar.asked().is_empty(),
            "{name}: the cookie was handed to the authenticator"
        );
    }
    for (name, headers) in [
        (
            "bearer",
            vec![("authorization", "Bearer dev-token-alpha-1")],
        ),
        (
            "bearer from another site",
            vec![
                ("authorization", "Bearer dev-token-alpha-1"),
                ("origin", EVIL),
            ],
        ),
        (
            "bearer and cookie",
            vec![
                ("authorization", "Bearer dev-token-alpha-1"),
                ("cookie", COOKIE),
            ],
        ),
    ] {
        let jar = Jar::new();
        let res = mcp_app(jar.clone())
            .oneshot(mcp_post(&headers))
            .await
            .unwrap();
        assert!(
            ![401, 403, 503].contains(&res.status().as_u16()),
            "{name}: {}",
            res.status()
        );
        assert_eq!(jar.asked(), ["bearer"], "{name}");
    }
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn serve(router: Router) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let service = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    addr
}

/// A real handshake: the status of a refusal is in the error, a success is a socket.
async fn open(addr: std::net::SocketAddr, path: &str, headers: Headers<'_>) -> Result<Ws, String> {
    let mut req = format!("ws://{addr}{path}").into_client_request().unwrap();
    for (name, value) in headers {
        req.headers_mut()
            .append(HeaderName::try_from(*name).unwrap(), value.parse().unwrap());
    }
    tokio_tungstenite::connect_async(req)
        .await
        .map(|(ws, _)| ws)
        .map_err(|e| e.to_string())
}

/// The seam of the slice, over a real socket: an agent's upgrade (a bearer, no `Origin`) is allowed, and a cookie
/// upgrade from another site, or from no page, is refused with 403 before the socket exists.
#[tokio::test]
async fn a_socket_upgrade_by_cookie_needs_the_page_and_one_by_bearer_does_not() {
    let (jar, fake) = (Jar::new(), Fake::ok());
    let addr = serve(router(jar.clone(), fake, with_page())).await;
    let bearer = ("authorization", "Bearer dev-token-alpha-1");
    let cookie = ("cookie", COOKIE);
    for (name, headers, opens) in [
        ("an agent: a bearer and no Origin", vec![bearer], true),
        (
            "an agent that sends an Origin",
            vec![bearer, ("origin", EVIL)],
            true,
        ),
        (
            "a bearer and a cookie, no Origin",
            vec![bearer, cookie],
            true,
        ),
        (
            "the page: a cookie and its Origin",
            vec![cookie, ("origin", APP)],
            true,
        ),
        (
            "a cookie, no Origin, same-origin metadata",
            vec![cookie, ("sec-fetch-site", "same-origin")],
            true,
        ),
        (
            "a cookie from another site",
            vec![cookie, ("origin", EVIL)],
            false,
        ),
        (
            "a cookie, Origin null",
            vec![cookie, ("origin", "null")],
            false,
        ),
        ("a cookie, no Origin", vec![cookie], false),
        (
            "a cookie, no Origin, cross-site metadata",
            vec![cookie, ("sec-fetch-site", "cross-site")],
            false,
        ),
        (
            "a cookie, two Origins",
            vec![cookie, ("origin", APP), ("origin", APP)],
            false,
        ),
    ] {
        match (open(addr, "/v1/ws", &headers).await, opens) {
            (Ok(mut ws), true) => {
                ws.close(None).await.unwrap();
            }
            (Err(e), false) => assert!(e.contains("403"), "{name}: {e}"),
            (got, _) => panic!("{name}: opens={opens}, got {:?}", got.map(|_| "a socket")),
        }
    }
    // The refusals reached no authenticator, and what each accepted socket was judged by is what it carried.
    assert_eq!(
        jar.asked(),
        ["bearer", "bearer", "bearer", "cookie", "cookie"]
    );
}

/// A socket opened by a cookie is the person's own: a frame on it is the principal of the cookie and goes through
/// the gate as any other (here a write to the fake submitter), so what the upgrade accepted is what the frames use.
#[tokio::test]
async fn a_socket_opened_by_the_page_carries_the_principal_of_its_cookie() {
    let fake = Fake::ok();
    let addr = serve(router(Jar::new(), fake.clone(), with_page())).await;
    let mut ws = open(addr, "/v1/ws", &[("cookie", COOKIE), ("origin", APP)])
        .await
        .unwrap();
    let frame =
        serde_json::json!({"id": "1", "tool": "paint", "file": "file_a", "ops": [add("k", "a")]});
    ws.send(Message::text(frame.to_string())).await.unwrap();
    let Some(Ok(Message::Text(reply))) = ws.next().await else {
        panic!("no reply")
    };
    let v: serde_json::Value = serde_json::from_str(reply.as_str()).unwrap();
    assert_eq!(v["status"], 200, "{v}");
    assert_eq!(fake.calls(), 1);
}
