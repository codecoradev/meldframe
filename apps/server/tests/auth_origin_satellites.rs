//! The cookie and `Origin` rules on the routes besides REST, `/v1/ws` and `/mcp` (ADR-0022, slice 4): the
//! snapshot, the live socket, the asset routes, the capture upload, the activity list and the review setter, and
//! the checkpoint routes. Each is asked, with a session cookie, the way a page and another site would ask it.
//! A GET is not held to the check, a request that is not one and every upgrade are, and a bearer token is judged
//! by its header on all of them. The REST and socket rows are in `auth_origin.rs`.

mod http_common;
mod satellite_common;

use axum::{
    body::Body,
    http::{HeaderName, Request},
};
use futures_util::StreamExt;
use http_common::{APP, COOKIE, EVIL, Jar, SID, TOKEN, with_page};
use satellite_common::{ROUTES, Route, app, ask, seen};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tower::ServiceExt;

fn with(r: &Route, headers: &[(&str, &str)]) -> Request<Body> {
    let mut req = ask(r, None);
    for (name, value) in headers {
        req.headers_mut()
            .append(HeaderName::try_from(*name).unwrap(), value.parse().unwrap());
    }
    req
}

/// What the route said (status and code) and what the authenticator was asked about.
async fn run(r: &Route, headers: &[(&str, &str)]) -> ((u16, String), Vec<&'static str>) {
    let jar = Jar::new();
    let res = app(jar.clone(), with_page())
        .oneshot(with(r, headers))
        .await
        .unwrap();
    let (status, _, code, _) = seen(res).await;
    ((status, code), jar.asked())
}

fn got(r: &Route) -> (u16, String) {
    (r.reached.0, r.reached.1.to_owned())
}

fn refused() -> (u16, String) {
    (403, "origin_not_allowed".to_owned())
}

/// A GET with a cookie is not held to the check, whether or not it carries an Origin, and a request of another
/// method is: from the page it reaches the route, from another site or from no page it is refused before the
/// authenticator is asked and before the body is read.
#[tokio::test]
async fn every_route_holds_a_cookie_to_the_origin_by_its_method() {
    for r in ROUTES {
        let cookie = ("cookie", COOKIE);
        let safe = r.method == "GET";
        let by_page = run(r, &[cookie, ("origin", APP)]).await;
        assert_eq!(
            by_page,
            (got(r), vec!["cookie"]),
            "{}: from the page",
            r.name
        );
        let by_metadata = run(r, &[cookie, ("sec-fetch-site", "same-origin")]).await;
        assert_eq!(
            by_metadata,
            (got(r), vec!["cookie"]),
            "{}: by metadata",
            r.name
        );
        for (what, headers) in [
            ("no Origin", vec![cookie]),
            ("another site", vec![cookie, ("origin", EVIL)]),
            ("Origin null", vec![cookie, ("origin", "null")]),
            (
                "two Origins",
                vec![cookie, ("origin", APP), ("origin", APP)],
            ),
            (
                "cross-site metadata",
                vec![cookie, ("sec-fetch-site", "cross-site")],
            ),
        ] {
            let (answer, asked) = run(r, &headers).await;
            let want = if safe {
                (got(r), vec!["cookie"])
            } else {
                (refused(), vec![])
            };
            assert_eq!((answer, asked), want, "{}: {what}", r.name);
        }
    }
}

/// An upgrade is held to the check on every route, a GET or not: that is how a socket is opened, and the
/// same-origin policy does not stop it.
#[tokio::test]
async fn an_upgrade_by_cookie_is_held_to_the_origin_on_every_route() {
    let upgrade = [("connection", "upgrade"), ("upgrade", "websocket")];
    for r in ROUTES {
        let mut from_page = vec![("cookie", COOKIE), ("origin", APP)];
        from_page.extend(upgrade);
        let (answer, asked) = run(r, &from_page).await;
        assert_ne!(answer, refused(), "{}: from the page", r.name);
        assert_eq!(asked, ["cookie"], "{}", r.name);
        for headers in [
            vec![("cookie", COOKIE)],
            vec![("cookie", COOKIE), ("origin", EVIL)],
            vec![("cookie", COOKIE), ("origin", "null")],
        ] {
            let mut headers = headers;
            headers.extend(upgrade);
            let outcome = run(r, &headers).await;
            assert_eq!(outcome, (refused(), vec![]), "{}: {headers:?}", r.name);
        }
        // Any Upgrade header counts, not only the one of a WebSocket.
        let outcome = run(r, &[("cookie", COOKIE), ("upgrade", "h2c")]).await;
        assert_eq!(outcome, (refused(), vec![]), "{}: another upgrade", r.name);
    }
}

/// A bearer token is judged by its header on every route: no Origin, another site's Origin, a good cookie from
/// another site beside it, an upgrade: none of it reaches the check, and the cookie is never asked about.
#[tokio::test]
async fn a_bearer_is_never_held_to_the_origin_on_any_route() {
    let bearer = ("authorization", "Bearer dev-token-alpha-1");
    for r in ROUTES {
        for (what, headers) in [
            ("bearer", vec![bearer]),
            ("another site", vec![bearer, ("origin", EVIL)]),
            (
                "a cookie from another site",
                vec![bearer, ("cookie", COOKIE), ("origin", EVIL)],
            ),
            (
                "an upgrade",
                vec![bearer, ("upgrade", "websocket"), ("connection", "upgrade")],
            ),
        ] {
            let outcome = run(r, &headers).await;
            let (answer, asked) = &outcome;
            assert_eq!(asked, &["bearer"], "{}: {what}", r.name);
            // The live route, asked as an upgrade, is no longer the plain refusal of a request that is not one.
            assert!(
                *answer == got(r) || (what == "an upgrade" && answer.0 != 403 && answer.0 != 401),
                "{}: {what}: {answer:?}",
                r.name
            );
        }
        // A wrong bearer is refused by its own header, and a good cookie beside it is not a second chance.
        let wrong = run(
            r,
            &[
                ("authorization", "Bearer nope"),
                ("cookie", COOKIE),
                ("origin", APP),
            ],
        )
        .await;
        assert_eq!(
            wrong,
            ((401, "unauthenticated".to_owned()), vec!["bearer"]),
            "{}",
            r.name
        );
    }
    assert_eq!(TOKEN, "dev-token-alpha-1");
}

/// The live socket over a real handshake: the page's cookie with its Origin opens it, another site's does not.
#[tokio::test]
async fn the_live_socket_opens_for_the_page_and_not_for_another_site() {
    let jar = Jar::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let service =
        app(jar.clone(), with_page()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let open = |headers: Vec<(&'static str, &'static str)>| async move {
        let mut req = format!("ws://{addr}/v1/live/f")
            .into_client_request()
            .unwrap();
        for (name, value) in headers {
            req.headers_mut()
                .append(HeaderName::from_static(name), value.parse().unwrap());
        }
        tokio_tungstenite::connect_async(req)
            .await
            .map(|(ws, _)| ws)
            .map_err(|e| e.to_string())
    };
    let cookie = ("cookie", COOKIE);
    for headers in [
        vec![("authorization", "Bearer dev-token-alpha-1")],
        vec![cookie, ("origin", APP)],
    ] {
        let mut ws = open(headers).await.expect("the handshake");
        // The socket is live: the server speaks first (a hello or a snapshot marker) or waits, and closes on drop.
        drop(tokio::time::timeout(std::time::Duration::from_millis(50), ws.next()).await);
    }
    for headers in [
        vec![cookie],
        vec![cookie, ("origin", EVIL)],
        vec![cookie, ("origin", "null")],
    ] {
        let err = open(headers.clone()).await.expect_err("a refusal");
        assert!(err.contains("403"), "{headers:?}: {err}");
    }
    assert_eq!(jar.asked(), ["bearer", "cookie"]);
    assert_eq!(SID, "sid-alpha-0123456789");
}
