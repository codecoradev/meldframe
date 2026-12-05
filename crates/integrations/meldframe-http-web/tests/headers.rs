//! The four headers are on every response the site makes, of every kind, and nowhere is one twice.

mod common;
use axum::Router;
use axum::http::{HeaderValue, header};
use axum::response::IntoResponse;
use axum::routing::get;
use common::{Fixture, Server, assert_headers, build};
use meldframe_http_web::{CSP, Headers, layer};

/// One request and the status it must get: what it is, the method, the target, the extra headers and the status.
type Kind = (
    &'static str,
    &'static str,
    &'static str,
    Vec<(&'static str, &'static str)>,
    u16,
);

/// Every kind of answer the site gives, each as a request.
fn kinds() -> Vec<Kind> {
    vec![
        ("the root", "GET", "/", vec![], 200),
        ("index.html", "GET", "/index.html", vec![], 200),
        ("a script", "GET", "/assets/index-AbCd1234.js", vec![], 200),
        (
            "a stylesheet",
            "GET",
            "/assets/app-WxYz9876.css",
            vec![],
            200,
        ),
        (
            "the wasm",
            "GET",
            "/assets/meldframe_wasm_bg-Qw12Er34.wasm",
            vec![],
            200,
        ),
        ("a font", "GET", "/assets/inter-Aa11Bb22.woff2", vec![], 200),
        ("an svg", "GET", "/favicon.svg", vec![], 200),
        ("HEAD of the root", "HEAD", "/", vec![], 200),
        (
            "HEAD of a script",
            "HEAD",
            "/assets/index-AbCd1234.js",
            vec![],
            200,
        ),
        (
            "a range",
            "GET",
            "/assets/index-AbCd1234.js",
            vec![("Range", "bytes=0-3")],
            206,
        ),
        (
            "a range that cannot be met",
            "GET",
            "/assets/index-AbCd1234.js",
            vec![("Range", "bytes=999-")],
            416,
        ),
        (
            "HEAD of a range that cannot be met",
            "HEAD",
            "/assets/index-AbCd1234.js",
            vec![("Range", "bytes=999-")],
            416,
        ),
        (
            "a file that is not there",
            "GET",
            "/nothing.js",
            vec![],
            404,
        ),
        (
            "HEAD of a file that is not there",
            "HEAD",
            "/nothing.js",
            vec![],
            404,
        ),
        ("a directory", "GET", "/assets/", vec![], 404),
        ("a dot file", "GET", "/.hidden", vec![], 404),
        (
            "an API path nobody took",
            "GET",
            "/v1/files/file_dev",
            vec![],
            404,
        ),
        (
            "a dot segment",
            "GET",
            "/%2e%2e/outside/secret.txt",
            vec![],
            400,
        ),
        ("an encoded separator", "GET", "/a%2fb", vec![], 400),
        ("a bad escape", "GET", "/%zz", vec![], 400),
        ("a bad escape on HEAD", "HEAD", "/%zz", vec![], 400),
        ("a NUL", "GET", "/a%00b", vec![], 400),
        ("an overlong UTF-8 slash", "GET", "/%c0%af", vec![], 400),
        ("a double slash", "GET", "//index.html", vec![], 400),
        ("POST", "POST", "/", vec![], 405),
        ("PUT", "PUT", "/index.html", vec![], 405),
        ("DELETE", "DELETE", "/index.html", vec![], 405),
        ("PATCH", "PATCH", "/", vec![], 405),
        ("OPTIONS", "OPTIONS", "/", vec![], 405),
        ("TRACE", "TRACE", "/", vec![], 405),
        ("a method nobody knows", "BREW", "/", vec![], 405),
    ]
}

async fn run_kinds(https: bool) {
    let fixture = Fixture::new();
    let server = Server::start(fixture.site_with(Headers::new(https))).await;
    for (what, method, target, extra, status) in kinds() {
        let reply = server.request(method, target, &extra).await;
        assert_eq!(reply.status, status, "{what}: status");
        assert_headers(&reply, https, what);
    }
    let long = format!("/{}", "a".repeat(2000));
    let reply = server.get(&long).await;
    assert_eq!(reply.status, 414, "a path that is too long");
    assert_headers(&reply, https, "a path that is too long");
    // A conditional request that is answered 304.
    let first = server.get("/assets/app-WxYz9876.css").await;
    let tag = first.header("etag").unwrap().to_string();
    let not_modified = server
        .get_with("/assets/app-WxYz9876.css", &[("If-None-Match", &tag)])
        .await;
    assert_eq!(not_modified.status, 304);
    assert_headers(&not_modified, https, "304");
}

#[tokio::test]
async fn every_kind_of_response_carries_the_headers_on_http() {
    run_kinds(false).await;
}

#[tokio::test]
async fn every_kind_of_response_carries_the_headers_and_hsts_on_https() {
    run_kinds(true).await;
}

#[tokio::test]
async fn the_policy_is_the_one_the_crate_exports() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    let reply = server.get("/").await;
    assert_eq!(reply.header("content-security-policy"), Some(CSP));
    // The parts the ADR names are in it, and the ones that would weaken it are not.
    for part in [
        "default-src 'self'",
        "object-src 'none'",
        "base-uri 'none'",
        "frame-ancestors 'none'",
        "connect-src 'self'",
    ] {
        assert!(CSP.contains(part), "{part}");
    }
    assert!(
        !CSP.contains("'unsafe-inline'") || CSP.contains("style-src"),
        "unsafe-inline only where written down"
    );
    assert!(!CSP.contains("'unsafe-eval'"), "no eval");
    assert!(!CSP.contains('*'), "no wildcard");
}

#[tokio::test]
async fn an_error_body_is_json_with_the_api_shape_and_never_cached() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for (path, code) in [("/nothing", "not_found"), ("/%zz", "bad_request")] {
        let reply = server.get(path).await;
        assert_eq!(reply.header("content-type"), Some("application/json"));
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        let text = reply.text();
        assert!(text.contains(&format!("\"code\":\"{code}\"")), "{text}");
        assert!(text.contains("\"retryable\":false"), "{text}");
        assert_eq!(
            reply.header("content-length"),
            Some(text.len().to_string().as_str())
        );
    }
    let method = server.get("/").await;
    assert_eq!(method.status, 200);
    let post = server.request("POST", "/", &[]).await;
    assert_eq!(post.header("allow"), Some("GET, HEAD"));
    assert!(post.text().contains("method_not_allowed"));
}

#[tokio::test]
async fn an_error_body_does_not_name_the_path_or_the_directory() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for path in ["/secret-path-name.txt", "/%zz-secret-path", "/.secret-dot"] {
        let text = server.get(path).await.text();
        assert!(
            !text.contains("secret-path") && !text.contains("secret-dot"),
            "{text}"
        );
        assert!(!text.contains(fixture.dist.to_str().unwrap()), "{text}");
    }
}

#[tokio::test]
async fn a_custom_policy_replaces_the_default_on_every_kind() {
    let fixture = Fixture::new();
    let custom = "default-src 'none'";
    let headers = Headers::new(false).with_csp(custom).unwrap();
    let server = Server::start(fixture.site_with(headers)).await;
    for (what, method, target, extra, _) in kinds() {
        let reply = server.request(method, target, &extra).await;
        assert_eq!(
            reply.header("content-security-policy"),
            Some(custom),
            "{what}"
        );
    }
}

#[test]
fn a_policy_that_is_not_a_header_value_is_refused() {
    for bad in [
        "",
        "   ",
        "default-src 'self'\r\nX-Evil: 1",
        "a\nb",
        "a\0b",
        "caf\u{e9}\u{0}",
    ] {
        assert!(Headers::new(false).with_csp(bad).is_err(), "{bad:?}");
    }
    assert!(Headers::new(false).with_csp("default-src 'self'").is_ok());
}

#[tokio::test]
async fn a_header_a_handler_set_is_replaced_not_added_to() {
    let app = Router::new().route(
        "/x",
        get(|| async {
            let mut r = "x".into_response();
            r.headers_mut().insert(
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src *"),
            );
            r.headers_mut()
                .insert("x-content-type-options", HeaderValue::from_static("sniff"));
            r.headers_mut().append(
                header::REFERRER_POLICY,
                HeaderValue::from_static("unsafe-url"),
            );
            r
        }),
    );
    let server = Server::router(layer(app, Headers::new(true))).await;
    let reply = server.get("/x").await;
    assert_eq!(reply.status, 200);
    assert_headers(&reply, true, "a handler that set its own");
}

#[tokio::test]
async fn the_layer_covers_what_the_router_answers_itself() {
    // axum's own 404 for a path with no route and its own 405 for a method a route does not take.
    let app = Router::new().route("/api", get(|| async { "ok" }));
    let server = Server::router(layer(app, Headers::new(true))).await;
    for (what, method, path, status) in [
        ("a route", "GET", "/api", 200),
        ("no route", "GET", "/nope", 404),
        ("a wrong method", "POST", "/api", 405),
    ] {
        let reply = server.request(method, path, &[]).await;
        assert_eq!(reply.status, status, "{what}");
        assert_headers(&reply, true, what);
    }
}

#[tokio::test]
async fn a_connection_serves_several_requests_and_each_has_the_headers() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    // Two requests in one write, the second closes the connection.
    let mut bytes = b"GET /nothing HTTP/1.1\r\nHost: x\r\n\r\n".to_vec();
    bytes.extend(build("GET", "/", &[], b""));
    let mut stream = tokio::net::TcpStream::connect(server.addr).await.unwrap();
    tokio::io::AsyncWriteExt::write_all(&mut stream, &bytes)
        .await
        .unwrap();
    let mut out = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut out)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&out).to_lowercase();
    assert_eq!(text.matches("http/1.1 ").count(), 2, "{text}");
    assert_eq!(
        text.matches("content-security-policy:").count(),
        2,
        "{text}"
    );
    assert_eq!(
        text.matches("x-content-type-options: nosniff").count(),
        2,
        "{text}"
    );
    assert_eq!(
        text.matches("referrer-policy: no-referrer").count(),
        2,
        "{text}"
    );
}
