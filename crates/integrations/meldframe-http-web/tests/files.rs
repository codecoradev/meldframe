//! What a file comes back as: its bytes, its type, how long it may be kept, and the same for `HEAD`.

mod common;
use common::{Fixture, INDEX, Server};

#[tokio::test]
async fn the_root_and_index_html_are_the_same_page() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    let root = server.get("/").await;
    let index = server.get("/index.html").await;
    assert_eq!(root.status, 200);
    assert_eq!(root.body, INDEX.as_bytes());
    assert_eq!(index.body, root.body);
    assert_eq!(
        root.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(root.header("cache-control"), Some("no-cache"));
}

#[tokio::test]
async fn there_is_no_fallback_to_index_html() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for path in [
        "/editor",
        "/files/file_dev",
        "/assets",
        "/index.htm",
        "/INDEX.HTML.bak",
        "/v1/health",
    ] {
        let reply = server.get(path).await;
        assert_eq!(reply.status, 404, "{path}");
        assert!(!reply.text().contains("<html"), "{path}");
    }
}

#[tokio::test]
async fn every_type_the_build_makes_has_its_own() {
    let fixture = Fixture::new();
    fixture.write("assets/x.mjs", "export {}");
    fixture.write("assets/x.json", "{}");
    fixture.write("assets/x.map", "{}");
    fixture.write("a.woff", "w");
    fixture.write("a.ttf", "w");
    fixture.write("a.otf", "w");
    fixture.write("a.png", "p");
    fixture.write("a.jpg", "p");
    fixture.write("a.jpeg", "p");
    fixture.write("a.gif", "p");
    fixture.write("a.webp", "p");
    fixture.write("a.avif", "p");
    fixture.write("a.ico", "p");
    fixture.write("a.txt", "t");
    fixture.write("a.webmanifest", "{}");
    fixture.write("noextension", "n");
    fixture.write("a.exe", "n");
    fixture.write("A.JS", "n");
    let server = fixture.serve().await;
    for (path, expected) in [
        (
            "/assets/index-AbCd1234.js",
            "text/javascript; charset=utf-8",
        ),
        ("/assets/x.mjs", "text/javascript; charset=utf-8"),
        ("/assets/app-WxYz9876.css", "text/css; charset=utf-8"),
        (
            "/assets/meldframe_wasm_bg-Qw12Er34.wasm",
            "application/wasm",
        ),
        ("/assets/inter-Aa11Bb22.woff2", "font/woff2"),
        ("/a.woff", "font/woff"),
        ("/a.ttf", "font/ttf"),
        ("/a.otf", "font/otf"),
        ("/favicon.svg", "image/svg+xml"),
        ("/a.png", "image/png"),
        ("/a.jpg", "image/jpeg"),
        ("/a.jpeg", "image/jpeg"),
        ("/a.gif", "image/gif"),
        ("/a.webp", "image/webp"),
        ("/a.avif", "image/avif"),
        ("/a.ico", "image/x-icon"),
        ("/assets/x.json", "application/json"),
        ("/assets/x.map", "application/json"),
        ("/a.webmanifest", "application/manifest+json"),
        ("/a.txt", "text/plain; charset=utf-8"),
        ("/noextension", "application/octet-stream"),
        ("/a.exe", "application/octet-stream"),
        ("/A.JS", "text/javascript; charset=utf-8"),
    ] {
        let reply = server.get(path).await;
        assert_eq!(reply.status, 200, "{path}");
        assert_eq!(reply.header("content-type"), Some(expected), "{path}");
    }
}

#[tokio::test]
async fn the_type_comes_from_the_requested_name_not_from_a_symlink_target() {
    #[cfg(unix)]
    {
        let fixture = Fixture::new();
        fixture.write("notes.txt", "<script>alert(1)</script>");
        std::os::unix::fs::symlink(
            fixture.dist.join("notes.txt"),
            fixture.dist.join("page.html"),
        )
        .unwrap();
        let server = fixture.serve().await;
        // Served as the type of the name asked for: a link cannot make a text file a page or the other way round.
        let reply = server.get("/page.html").await;
        assert_eq!(reply.status, 200);
        assert_eq!(
            reply.header("content-type"),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    }
}

#[tokio::test]
async fn hashed_assets_are_immutable_and_everything_else_is_revalidated() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for (path, cache) in [
        (
            "/assets/index-AbCd1234.js",
            "public, max-age=31536000, immutable",
        ),
        (
            "/assets/app-WxYz9876.css",
            "public, max-age=31536000, immutable",
        ),
        (
            "/assets/meldframe_wasm_bg-Qw12Er34.wasm",
            "public, max-age=31536000, immutable",
        ),
        (
            "/assets/inter-Aa11Bb22.woff2",
            "public, max-age=31536000, immutable",
        ),
        ("/assets/plain.js", "no-cache"),
        ("/index.html", "no-cache"),
        ("/", "no-cache"),
        ("/favicon.svg", "no-cache"),
    ] {
        let reply = server.get(path).await;
        assert_eq!(reply.header("cache-control"), Some(cache), "{path}");
    }
    // Errors are never kept.
    for path in [
        "/missing.js",
        "/assets/missing-AbCd1234.js",
        "/%zz",
        "/assets/",
    ] {
        assert_eq!(
            server.get(path).await.header("cache-control"),
            Some("no-store"),
            "{path}"
        );
    }
}

#[tokio::test]
async fn head_has_the_headers_of_get_and_no_body() {
    let fixture = Fixture::new();
    fixture.write("assets/big-Zz99Yy88.bin", vec![7u8; 100_000]);
    let server = fixture.serve().await;
    for path in [
        "/",
        "/index.html",
        "/assets/index-AbCd1234.js",
        "/assets/big-Zz99Yy88.bin",
        "/favicon.svg",
    ] {
        let get = server.get(path).await;
        let head = server.head(path).await;
        assert_eq!(head.status, get.status, "{path}");
        assert!(head.body.is_empty(), "{path}: HEAD has no body");
        for name in [
            "content-type",
            "content-length",
            "etag",
            "cache-control",
            "accept-ranges",
            "content-security-policy",
        ] {
            assert_eq!(head.header(name), get.header(name), "{path}: {name}");
        }
        assert_eq!(
            head.header("content-length"),
            Some(get.body.len().to_string().as_str()),
            "{path}"
        );
    }
    let missing = server.head("/missing").await;
    assert_eq!((missing.status, missing.body.len()), (404, 0));
    assert!(
        missing
            .header("content-length")
            .unwrap()
            .parse::<usize>()
            .unwrap()
            > 0
    );
}

#[tokio::test]
async fn a_query_string_is_ignored_and_a_fragment_never_arrives() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for target in [
        "/?tokens",
        "/?states&react",
        "/index.html?x=1",
        "/?../outside/secret.txt",
        "/?%2e%2e/",
        "/assets/plain.js?v=2",
    ] {
        let reply = server.get(target).await;
        assert_eq!(reply.status, 200, "{target}");
        assert!(!reply.text().contains(common::SECRET), "{target}");
    }
}

#[tokio::test]
async fn odd_names_that_are_files() {
    let fixture = Fixture::new();
    fixture.write("caf\u{e9}.txt", "e");
    fixture.write("a b.txt", "space");
    fixture.write("a+b.txt", "plus");
    fixture.write("100%.txt", "percent");
    fixture.write("a..b", "dots");
    fixture.write("assets/UPPER.CSS", "x");
    let server = fixture.serve().await;
    for (target, body) in [
        ("/caf%C3%A9.txt", "e"),
        ("/caf%c3%a9.txt", "e"),
        ("/a%20b.txt", "space"),
        ("/a+b.txt", "plus"),
        ("/a%2Bb.txt", "plus"),
        ("/100%25.txt", "percent"),
        ("/a..b", "dots"),
        ("/assets/UPPER.CSS", "x"),
    ] {
        let reply = server.get(target).await;
        assert_eq!(
            (reply.status, reply.text().as_str()),
            (200, body),
            "{target}"
        );
    }
    // The names that are not there stay not there: a plus is not a space, an escaped file is not its unescaped neighbour.
    for target in ["/a%2520b.txt", "/a%20b", "/100%.txt"] {
        assert!(
            [400, 404].contains(&server.get(target).await.status),
            "{target}"
        );
    }
}

#[tokio::test]
async fn files_of_every_size_arrive_whole() {
    // Around the size of one read and several of them, and the empty file.
    let sizes = [
        0usize,
        1,
        65_535,
        65_536,
        65_537,
        3 * 65_536,
        3 * 65_536 + 5,
        3_000_000,
    ];
    let fixture = Fixture::new();
    for size in sizes {
        let bytes: Vec<u8> = (0..size)
            .map(|i| (i.wrapping_mul(31) % 251) as u8)
            .collect();
        fixture.write(&format!("assets/size-{size}.bin"), bytes);
    }
    let server = fixture.serve().await;
    for size in sizes {
        let reply = server.get(&format!("/assets/size-{size}.bin")).await;
        assert_eq!(reply.status, 200, "{size}");
        assert_eq!(
            reply.header("content-length"),
            Some(size.to_string().as_str()),
            "{size}"
        );
        let expected: Vec<u8> = (0..size)
            .map(|i| (i.wrapping_mul(31) % 251) as u8)
            .collect();
        assert!(reply.body == expected, "{size}: the bytes differ");
    }
}

#[tokio::test]
async fn the_etag_is_stable_and_follows_the_file() {
    let fixture = Fixture::new();
    fixture.write("changing.txt", "one");
    let server = fixture.serve().await;
    let a = server.get("/changing.txt").await;
    let b = server.get("/changing.txt").await;
    let tag = a.header("etag").unwrap().to_string();
    assert_eq!(b.header("etag"), Some(tag.as_str()));
    assert!(tag.starts_with('"') && tag.ends_with('"') && !tag.starts_with("W/"));
    fixture.write("changing.txt", "two!");
    let c = server.get("/changing.txt").await;
    assert_ne!(
        c.header("etag"),
        Some(tag.as_str()),
        "a changed file has another tag"
    );
    assert_eq!(c.text(), "two!");
}

#[tokio::test]
async fn if_none_match_gives_304_for_the_tag_and_200_for_another() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    let first = server.get("/assets/app-WxYz9876.css").await;
    let tag = first.header("etag").unwrap().to_string();
    let weak = format!("W/{tag}");
    let list = format!("\"nope\", {tag}, \"other\"");
    for (what, value) in [
        ("the tag", tag.as_str()),
        ("a weak form of it", weak.as_str()),
        ("one of a list", list.as_str()),
        ("a star", "*"),
    ] {
        let reply = server
            .get_with("/assets/app-WxYz9876.css", &[("If-None-Match", value)])
            .await;
        assert_eq!(reply.status, 304, "{what}");
        assert!(reply.body.is_empty(), "{what}");
        assert_eq!(reply.header("etag"), Some(tag.as_str()), "{what}");
        assert_eq!(
            reply.header("cache-control"),
            Some("public, max-age=31536000, immutable"),
            "{what}"
        );
        assert_eq!(
            reply.header("content-length"),
            None,
            "{what}: a 304 has no length of its own"
        );
    }
    for (what, value) in [
        ("another tag", "\"deadbeef\""),
        ("nothing useful", "x"),
        ("empty", ""),
    ] {
        let reply = server
            .get_with("/assets/app-WxYz9876.css", &[("If-None-Match", value)])
            .await;
        assert_eq!(reply.status, 200, "{what}");
    }
    let head = server
        .request(
            "HEAD",
            "/assets/app-WxYz9876.css",
            &[("If-None-Match", &tag)],
        )
        .await;
    assert_eq!(head.status, 304);
    // A missing file is 404 whatever the validator says.
    let missing = server
        .get_with("/nope.css", &[("If-None-Match", "*")])
        .await;
    assert_eq!(missing.status, 404);
}

#[tokio::test]
async fn a_keep_alive_connection_serves_a_file_after_a_head() {
    let fixture = Fixture::new();
    let server = Server::start(fixture.site()).await;
    let mut bytes = b"HEAD / HTTP/1.1\r\nHost: x\r\n\r\n".to_vec();
    bytes.extend(common::build("GET", "/favicon.svg", &[], b""));
    let mut stream = tokio::net::TcpStream::connect(server.addr).await.unwrap();
    tokio::io::AsyncWriteExt::write_all(&mut stream, &bytes)
        .await
        .unwrap();
    let mut out = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut out)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&out);
    assert_eq!(text.matches("HTTP/1.1 200").count(), 2, "{text}");
    assert!(
        text.ends_with("/>"),
        "the second answer has its body: {text}"
    );
}

/// hyper, and axum's router before it, drop the body of an answer to `HEAD` by themselves, so over a socket or through the
/// router a handler that sends one still looks right (a mutant that sends the body survives: it is equivalent). The service
/// is asked directly here, with no server in between, and what it pins is the router as it is built.
#[tokio::test]
async fn the_service_itself_sends_no_body_for_head() {
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt;

    let fixture = Fixture::new();
    let router = fixture.site().router();
    for path in ["/", "/assets/index-AbCd1234.js", "/missing", "/%zz"] {
        let request = Request::builder()
            .method("HEAD")
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(body.is_empty(), "{path}: {} bytes", body.len());
    }
    let request = Request::builder()
        .method("GET")
        .uri("/")
        .body(Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .len(),
        INDEX.len()
    );
}
