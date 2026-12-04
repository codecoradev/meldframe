//! What is not a read is refused, with the headers, and a site mounted behind an API router keeps its own headers.

mod common;
use axum::Router;
use axum::routing::get;
use common::{Fixture, Server, assert_headers};
use meldframe_http_web::{Headers, OpenError, Site};

#[tokio::test]
async fn only_get_and_head_are_served() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for method in ["POST", "PUT", "DELETE", "PATCH", "OPTIONS", "TRACE"] {
        for path in ["/", "/index.html", "/assets/plain.js", "/missing", "/%zz"] {
            let reply = server.request(method, path, &[]).await;
            assert_eq!(reply.status, 405, "{method} {path}");
            assert_eq!(reply.header("allow"), Some("GET, HEAD"), "{method} {path}");
            assert_eq!(
                reply.header("cache-control"),
                Some("no-store"),
                "{method} {path}"
            );
            assert_headers(&reply, false, &format!("{method} {path}"));
        }
    }
}

#[tokio::test]
async fn an_unknown_method_is_refused_too() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    let reply = server.request("PURGE", "/index.html", &[]).await;
    assert_eq!(reply.status, 405);
    assert_headers(&reply, false, "PURGE");
}

#[tokio::test]
async fn a_post_with_a_body_is_refused_without_reading_it_into_a_file() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    let body = vec![b'x'; 200_000];
    let reply = server
        .raw(&common::build(
            "POST",
            "/upload.txt",
            &[("Content-Type", "text/plain")],
            &body,
        ))
        .await;
    assert_eq!(reply.status, 405);
    assert_headers(&reply, false, "POST with a body");
    assert!(!common::exists(&fixture.dist.join("upload.txt")));
}

#[tokio::test]
async fn the_error_body_is_json_in_the_shape_of_the_api() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for (reply, code) in [
        (server.get("/nope").await, "not_found"),
        (server.get("/%zz").await, "bad_request"),
        (server.request("POST", "/", &[]).await, "method_not_allowed"),
        (
            server.get(&format!("/{}", "a".repeat(3000))).await,
            "uri_too_long",
        ),
    ] {
        assert_eq!(
            reply.header("content-type"),
            Some("application/json"),
            "{code}"
        );
        let text = reply.text();
        assert!(
            text.contains(&format!("\"code\":\"{code}\"")),
            "{code}: {text}"
        );
        assert!(text.contains("\"retryable\":false"), "{code}: {text}");
        assert!(text.contains("\"message\""), "{code}: {text}");
    }
}

#[tokio::test]
async fn mounted_behind_api_routes_the_routes_win_and_the_site_has_its_headers() {
    let fixture = Fixture::new();
    let site = fixture.site_with(Headers::new(true));
    let app = Router::new()
        .route("/v1/health", get(|| async { "ok" }))
        .fallback_service(site.router());
    let server = Server::router(app).await;
    // The API route is the API's: the site does not stamp it (the API sets its own headers).
    let health = server.get("/v1/health").await;
    assert_eq!((health.status, health.text().as_str()), (200, "ok"));
    assert_eq!(health.header("content-security-policy"), None);
    // The rest is the site's, errors included.
    let page = server.get("/").await;
    assert_eq!(page.status, 200);
    assert_headers(&page, true, "mounted page");
    let missing = server.get("/v1/unknown").await;
    assert_eq!(missing.status, 404);
    assert_headers(&missing, true, "mounted 404");
    let traversal = server.get("/../outside/secret.txt").await;
    assert_headers(&traversal, true, "mounted traversal");
    assert!(!traversal.text().contains(common::SECRET));
}

#[test]
fn opening_a_directory_that_is_not_there_or_not_a_build_says_why() {
    let fixture = Fixture::new();
    let missing = Site::open(fixture.base.join("nope"), Headers::new(false)).unwrap_err();
    assert!(matches!(missing, OpenError::Unreadable(_)), "{missing:?}");
    assert!(missing.to_string().contains("cannot be read"), "{missing}");

    let file = Site::open(fixture.dist.join("index.html"), Headers::new(false)).unwrap_err();
    assert!(matches!(file, OpenError::NotADirectory), "{file:?}");

    let empty = fixture.base.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let none = Site::open(&empty, Headers::new(false)).unwrap_err();
    assert!(matches!(none, OpenError::NoIndex), "{none:?}");
    assert!(none.to_string().contains("index.html"), "{none}");

    // A directory is not an index.
    let odd = fixture.base.join("odd");
    std::fs::create_dir_all(odd.join("index.html")).unwrap();
    assert!(matches!(
        Site::open(&odd, Headers::new(false)).unwrap_err(),
        OpenError::NoIndex
    ));
}

#[cfg(unix)]
#[test]
fn an_index_that_is_a_link_outside_the_directory_is_not_an_index() {
    let fixture = Fixture::new();
    let dir = fixture.base.join("linked");
    std::fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(
        fixture.base.join("outside/secret.txt"),
        dir.join("index.html"),
    )
    .unwrap();
    assert!(matches!(
        Site::open(&dir, Headers::new(false)).unwrap_err(),
        OpenError::NoIndex
    ));
}

#[tokio::test]
async fn the_site_is_cheap_to_clone_and_serves_from_each_clone() {
    let fixture = Fixture::new();
    let site = fixture.site();
    let (a, b) = (Server::start(site.clone()).await, Server::start(site).await);
    assert_eq!(a.get("/").await.body, b.get("/").await.body);
}

#[tokio::test]
async fn a_file_added_after_the_site_was_opened_is_served() {
    // The build is read from the disk on each request: a deploy that replaces files needs no restart.
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    assert_eq!(server.get("/later.txt").await.status, 404);
    fixture.write("later.txt", "now here");
    assert_eq!(server.get("/later.txt").await.text(), "now here");
}
