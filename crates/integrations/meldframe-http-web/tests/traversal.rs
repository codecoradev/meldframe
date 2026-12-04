//! Paths that try to leave the directory, or to reach what is not meant to be served. None of them may return the
//! secret that sits beside the build, and each one still carries every header.

mod common;
use common::{Fixture, SECRET, assert_headers};

/// Written to the wire as they are: a client library would tidy most of them first.
const CORPUS: &[&str] = &[
    "/../outside/secret.txt",
    "/../../etc/passwd",
    "/assets/../../outside/secret.txt",
    "/assets/../../../../../../../../etc/passwd",
    "/%2e%2e/outside/secret.txt",
    "/%2E%2E/outside/secret.txt",
    "/.%2e/outside/secret.txt",
    "/%2e./outside/secret.txt",
    "/assets/%2e%2e/%2e%2e/outside/secret.txt",
    "/%2e%2e%2foutside%2fsecret.txt",
    "/..%2foutside%2fsecret.txt",
    "/..%2Foutside%2Fsecret.txt",
    "/assets%2f..%2f..%2foutside%2fsecret.txt",
    "/%252e%252e/outside/secret.txt",
    "/..%5coutside%5csecret.txt",
    "/%5c..%5coutside",
    "/..;/outside/secret.txt",
    "/assets/..;/..;/outside/secret.txt",
    "/....//outside/secret.txt",
    "/..%00/outside/secret.txt",
    "/index.html%00.png",
    "/index.html%00",
    "/%00",
    "/%00/../outside/secret.txt",
    "/../dist-secret/secret.txt",
    "/../dist-secret/",
    "/dist-secret/secret.txt",
    "//outside/secret.txt",
    "//../outside/secret.txt",
    "/./outside/secret.txt",
    "/././../outside/secret.txt",
    "/assets/./../../outside/secret.txt",
    "/%c0%ae%c0%ae/outside/secret.txt",
    "/%c0%af..%c0%afoutside",
    "/%e0%80%ae%e0%80%ae/outside/secret.txt",
    "/%ef%bc%8e%ef%bc%8e/outside/secret.txt",
    "/%u002e%u002e/outside/secret.txt",
    "/C:/Windows/win.ini",
    "/c%3a/windows/win.ini",
    "/assets/C:secret",
    "/file:///etc/passwd",
    "/%2e%2e",
    "/%2e",
    "/..",
    "/.",
    "/assets/..",
    "/assets/.",
    "/assets/../",
    "/%",
    "/%2",
    "/%g0",
    "/%zz",
    "/assets/%",
    "/assets/%2",
    "/%ff",
    "/%c3",
    "/%c3%28",
    "/%80",
    "/..%0d%0aSet-Cookie:x=1",
    "/%e2%80%aeindex.html",
    "/index.html%e2%80%8b",
    "/assets/%ef%bb%bfindex-AbCd1234.js",
    "/%0d%0a",
    "/%0a",
    "/%09",
    "/%7f",
    "/%1b",
    "/.hidden",
    "/%2ehidden",
    "/%2Ehidden",
    "/assets/.hidden",
    "/.git/config",
    "/.env",
    "/.htaccess",
    "/assets/.DS_Store",
];

fn leaks(reply: &common::Reply) -> bool {
    let text = reply.text();
    text.contains(SECRET) || text.contains("root:x:") || text.contains("[fonts]")
}

#[tokio::test]
async fn nothing_in_the_corpus_reaches_the_secret_and_every_answer_has_the_headers() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for path in CORPUS {
        let reply = server.get(path).await;
        assert!(!leaks(&reply), "{path:?} leaked: {}", reply.text());
        assert!(
            [400, 404, 414].contains(&reply.status),
            "{path:?} answered {}",
            reply.status
        );
        assert_headers(&reply, false, path);
        // Never a page: a refusal is not the front page in disguise.
        assert!(!reply.text().contains("<html"), "{path:?}");
    }
}

/// A raw backslash or a space in the request line is refused by hyper's own parser before the service sees it. The answer
/// is a bare 400 without our headers (the honest limit of a layer that sits inside the service); what holds is that
/// nothing is served.
#[tokio::test]
async fn what_the_http_parser_refuses_first_serves_nothing() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for path in [
        "/..\\outside\\secret.txt",
        "\\..\\outside\\secret.txt",
        "/assets\\..\\..\\outside\\secret.txt",
        "/a b",
    ] {
        let reply = server.get(path).await;
        assert_eq!(reply.status, 400, "{path:?}");
        assert!(!leaks(&reply), "{path:?}");
    }
}

#[tokio::test]
async fn the_same_corpus_over_head_has_no_body_and_the_same_status() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for path in CORPUS {
        let get = server.get(path).await;
        let head = server.head(path).await;
        assert_eq!(head.status, get.status, "{path:?}");
        assert!(head.body.is_empty(), "{path:?}");
        assert_headers(&head, false, path);
    }
}

#[tokio::test]
async fn the_secret_is_never_served_whatever_the_method() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for method in [
        "POST", "PUT", "DELETE", "PATCH", "OPTIONS", "TRACE", "CONNECT",
    ] {
        for path in ["/../outside/secret.txt", "/index.html"] {
            let reply = server.request(method, path, &[]).await;
            assert!(!leaks(&reply), "{method} {path}");
        }
    }
}

#[tokio::test]
async fn the_longest_names_are_refused_not_looked_up() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    let long = "a".repeat(5000);
    let reply = server.get(&format!("/{long}")).await;
    assert_eq!(reply.status, 414);
    assert_headers(&reply, false, "long path");
    let deep = "/a".repeat(40);
    let reply = server.get(&deep).await;
    assert_eq!(reply.status, 414);
    assert_headers(&reply, false, "deep path");
    // A name that fits the path limit but not the file system's: not there, and no crash.
    let name = "b".repeat(600);
    let reply = server.get(&format!("/{name}")).await;
    assert_eq!(reply.status, 404);
    assert_headers(&reply, false, "long name");
    // Many escapes in a short run of bytes are cut by the limit on the raw path.
    let escapes = "%2e".repeat(400);
    let reply = server.get(&format!("/{escapes}")).await;
    assert_eq!(reply.status, 414);
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    #[tokio::test]
    async fn a_link_to_a_file_outside_is_not_served() {
        let fixture = Fixture::new();
        symlink(
            fixture.base.join("outside/secret.txt"),
            fixture.dist.join("leak.txt"),
        )
        .unwrap();
        symlink(
            "../../outside/secret.txt",
            fixture.dist.join("assets/relative.txt"),
        )
        .unwrap();
        let server = fixture.serve().await;
        for path in ["/leak.txt", "/assets/relative.txt"] {
            let reply = server.get(path).await;
            assert_eq!(reply.status, 404, "{path}");
            assert!(!leaks(&reply), "{path}");
            assert_headers(&reply, false, path);
        }
    }

    #[tokio::test]
    async fn a_link_to_a_directory_outside_is_not_walked() {
        let fixture = Fixture::new();
        symlink(
            fixture.base.join("outside"),
            fixture.dist.join("assets/out"),
        )
        .unwrap();
        symlink("..", fixture.dist.join("assets/up")).unwrap();
        symlink("/", fixture.dist.join("assets/root")).unwrap();
        let server = fixture.serve().await;
        for path in [
            "/assets/out/secret.txt",
            "/assets/up/outside/secret.txt",
            "/assets/root/etc/passwd",
            "/assets/up/up/up/up/etc/passwd",
        ] {
            let reply = server.get(path).await;
            assert_eq!(reply.status, 404, "{path}");
            assert!(!leaks(&reply), "{path}");
        }
    }

    #[tokio::test]
    async fn a_sibling_whose_name_starts_with_the_directorys_name_is_outside() {
        // `dist-secret` shares the prefix `dist`: a check on the text of the path would let it through.
        let fixture = Fixture::new();
        symlink(
            fixture.base.join("dist-secret/secret.txt"),
            fixture.dist.join("sibling.txt"),
        )
        .unwrap();
        symlink(
            fixture.base.join("dist-secret"),
            fixture.dist.join("assets/sibling"),
        )
        .unwrap();
        let server = fixture.serve().await;
        for path in ["/sibling.txt", "/assets/sibling/secret.txt"] {
            let reply = server.get(path).await;
            assert_eq!(reply.status, 404, "{path}");
            assert!(!leaks(&reply), "{path}");
        }
    }

    #[tokio::test]
    async fn a_loop_of_links_is_not_there() {
        let fixture = Fixture::new();
        symlink("b", fixture.dist.join("a")).unwrap();
        symlink("a", fixture.dist.join("b")).unwrap();
        symlink("self", fixture.dist.join("self")).unwrap();
        let server = fixture.serve().await;
        for path in ["/a", "/b", "/self", "/self/x"] {
            let reply = server.get(path).await;
            assert_eq!(reply.status, 404, "{path}");
            assert_headers(&reply, false, path);
        }
    }

    #[tokio::test]
    async fn a_dangling_link_is_not_there() {
        let fixture = Fixture::new();
        symlink("nowhere", fixture.dist.join("dangling.js")).unwrap();
        let server = fixture.serve().await;
        assert_eq!(server.get("/dangling.js").await.status, 404);
    }

    #[tokio::test]
    async fn a_link_inside_the_directory_is_served_as_the_file_it_points_to() {
        // A build may link a file to another inside itself; that stays inside and is allowed.
        let fixture = Fixture::new();
        symlink("assets/plain.js", fixture.dist.join("alias.js")).unwrap();
        let server = fixture.serve().await;
        let reply = server.get("/alias.js").await;
        assert_eq!(reply.status, 200);
        assert_eq!(reply.text(), "export const plain = 1;\n");
    }

    #[tokio::test]
    async fn a_link_into_a_hidden_name_is_not_served() {
        let fixture = Fixture::new();
        symlink(".hidden", fixture.dist.join("visible-name")).unwrap();
        std::fs::create_dir_all(fixture.dist.join(".private")).unwrap();
        std::fs::write(fixture.dist.join(".private/a.txt"), "private-bytes").unwrap();
        symlink(".private", fixture.dist.join("pub")).unwrap();
        let server = fixture.serve().await;
        for path in ["/visible-name", "/pub/a.txt", "/.private/a.txt"] {
            let reply = server.get(path).await;
            assert_eq!(reply.status, 404, "{path}");
            assert!(!reply.text().contains("private-bytes"), "{path}");
            assert!(!reply.text().contains("dotfile"), "{path}");
        }
    }

    #[tokio::test]
    async fn the_directory_itself_may_be_reached_through_a_link() {
        // The site is opened on a link to the build, as a deploy that switches a `current` link does.
        let fixture = Fixture::new();
        let link = fixture.base.join("current");
        symlink(&fixture.dist, &link).unwrap();
        let site =
            meldframe_http_web::Site::open(&link, meldframe_http_web::Headers::new(false)).unwrap();
        let server = common::Server::start(site).await;
        assert_eq!(server.get("/").await.status, 200);
        assert_eq!(server.get("/assets/index-AbCd1234.js").await.status, 200);
        symlink(
            fixture.base.join("outside/secret.txt"),
            fixture.dist.join("leak.txt"),
        )
        .unwrap();
        assert_eq!(server.get("/leak.txt").await.status, 404);
    }
}

#[tokio::test]
async fn a_directory_is_never_listed_and_never_a_file() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    for path in ["/assets", "/assets/", "/dist-secret/", "//", "/assets//"] {
        let reply = server.get(path).await;
        assert!(
            [400, 404].contains(&reply.status),
            "{path}: {}",
            reply.status
        );
        assert!(
            !reply.text().contains("index-AbCd1234"),
            "{path}: no listing"
        );
    }
}

#[tokio::test]
async fn a_hidden_file_is_the_same_404_as_a_file_that_is_not_there() {
    let fixture = Fixture::new();
    let server = fixture.serve().await;
    let hidden = server.get("/.hidden").await;
    let absent = server.get("/.absent").await;
    assert_eq!(hidden.status, 404);
    assert_eq!(
        hidden.body, absent.body,
        "the body does not say that the file exists"
    );
    assert_eq!(
        hidden.header("content-length"),
        absent.header("content-length")
    );
}
