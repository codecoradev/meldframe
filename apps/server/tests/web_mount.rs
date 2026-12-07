//! ADR-0022, slice 13c: the real binary serves the built editor from its own origin when `MELDFRAME_WEB_DIR` names the
//! build, and serves nothing when it is unset. The pages come last: every route of the API, the metadata of `/mcp` and
//! the gate keep answering as they did, and a file of the build never shadows one of them. The page headers are the
//! site's only (the API's answers carry no policy of their own here), and `Strict-Transport-Security` follows the
//! scheme of `MELDFRAME_PUBLIC_ORIGIN`. What this does not run: a browser (`packages/web-e2e/scripts/csp-e2e.mjs` does,
//! against the binary), TLS (the https case is read off the header of a server that speaks http), a reverse proxy.

mod boot_world;
mod server_process;
mod web_build;

use boot_world::{WEB, up};
use meldframe_http_web::CSP;
use server_process::*;
use web_build::{Build, INDEX};

const VAR: &str = "MELDFRAME_WEB_DIR";
const HEADERS: [&str; 3] = [
    "content-security-policy",
    "x-content-type-options",
    "referrer-policy",
];
/// The sign-in client the binary needs beside an origin and an issuer; nothing here is a real secret.
const CLIENT: [(&str, &str); 2] = [
    ("MELDFRAME_OIDC_CLIENT_ID", WEB),
    (
        "MELDFRAME_OIDC_CLIENT_SECRET",
        "test-secret-0123456789abcdef",
    ),
];

fn bearer() -> [(&'static str, String); 1] {
    [("authorization", format!("Bearer {TOKEN}"))]
}

#[tokio::test]
async fn the_editor_is_served_with_the_page_headers_on_a_file_and_on_a_refusal() {
    let build = Build::new();
    let run = start(&[(VAR, build.dir())]);
    assert!(
        run.lines.iter().any(|l| l.starts_with("editor in ")),
        "{:?}",
        run.lines
    );

    let (status, headers, body) = get(&run, "/", &[]).await;
    assert_eq!((status, body.as_str()), (200, INDEX));
    assert_eq!(header(&headers, "content-security-policy"), Some(CSP));
    assert_eq!(header(&headers, "x-content-type-options"), Some("nosniff"));
    assert_eq!(header(&headers, "referrer-policy"), Some("no-referrer"));
    // No origin is configured, so this is not a deployment that said it is https: no HSTS.
    assert_eq!(header(&headers, "strict-transport-security"), None);
    assert_eq!(header(&headers, "cache-control"), Some("no-cache"));

    let (status, headers, _) = get(&run, "/assets/index-AbCd1234.js", &[]).await;
    assert_eq!(status, 200);
    assert!(
        header(&headers, "cache-control").is_some_and(|c| c.contains("immutable")),
        "{headers:?}"
    );
    for name in HEADERS {
        assert!(header(&headers, name).is_some(), "{name}: {headers:?}");
    }

    // A path the build does not have is a refusal of the site, with the same headers and the API's shape.
    let (status, headers, body) = get(&run, "/nothing-here.js", &[]).await;
    assert_eq!(status, 404);
    for name in HEADERS {
        assert!(header(&headers, name).is_some(), "{name}: {headers:?}");
    }
    assert!(body.contains("\"not_found\""), "{body}");
    // A path that leaves the build is refused, and the secret beside it is not in any answer.
    for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/.hidden"] {
        let (status, _, body) = get(&run, path, &[]).await;
        assert!(status == 400 || status == 404, "{path}: {status}");
        assert!(!body.contains(web_build::SECRET), "{path}");
    }
    // HEAD is a GET without a body; any other method is a 405 of the site with its headers.
    let (status, headers, body) = send(&run, "HEAD", "/", &[]).await;
    assert_eq!((status, body.as_str()), (200, ""));
    assert_eq!(header(&headers, "content-security-policy"), Some(CSP));
    let (status, headers, _) = send(&run, "DELETE", "/", &[]).await;
    assert_eq!(status, 405);
    assert_eq!(header(&headers, "content-security-policy"), Some(CSP));
}

/// What a path answers: the parts of an answer that the API decides.
async fn probe(
    run: &Running,
    authorized: bool,
) -> Vec<(String, u16, Option<String>, Option<String>, String)> {
    let auth = bearer();
    let with: Vec<(&str, &str)> = match authorized {
        true => vec![(auth[0].0, auth[0].1.as_str())],
        false => vec![],
    };
    let mut out = Vec::new();
    for (method, path) in [
        ("GET", "/v1/health"),
        ("POST", "/v1/health"),
        ("GET", "/v1/nope"),
        ("GET", "/v1/files/file_x"),
        ("GET", "/v1/session"),
        ("POST", "/captures/x"),
        ("GET", "/mcp/x"),
        ("GET", "/.well-known/oauth-protected-resource/mcp"),
        ("GET", "/.well-known/nothing"),
    ] {
        let (status, headers, body) = send(run, method, path, &with).await;
        out.push((
            format!("{method} {path}"),
            status,
            header(&headers, "content-type").map(str::to_owned),
            header(&headers, "www-authenticate").map(str::to_owned),
            body,
        ));
    }
    let (status, headers, body) = post_mcp(run, &with).await;
    out.push((
        "POST /mcp".into(),
        status,
        header(&headers, "content-type").map(str::to_owned),
        header(&headers, "www-authenticate").map(str::to_owned),
        body,
    ));
    out
}

#[tokio::test]
async fn every_api_path_answers_as_it_does_with_no_editor_and_no_file_shadows_it() {
    let build = Build::new();
    let with = start(&[(VAR, build.dir())]);
    let without = start(&[]);
    for authorized in [false, true] {
        let a = probe(&with, authorized).await;
        let b = probe(&without, authorized).await;
        assert_eq!(a, b, "authorized {authorized}");
        // The files named like routes are in the build and are in no answer.
        assert!(a.iter().all(|r| !r.4.contains("FILE-NOT-THE-API")));
    }
    // The API's answers carry no page policy: it is the page's, and a second policy would be intersected with it.
    let (status, headers, body) = get(&with, "/v1/health", &[]).await;
    assert_eq!((status, body.as_str()), (200, r#"{"status":"ok"}"#));
    assert_eq!(header(&headers, "content-security-policy"), None);
    let (status, headers, _) = post_mcp(&with, &[]).await;
    assert_eq!(status, 401);
    assert_eq!(header(&headers, "content-security-policy"), None);
}

#[tokio::test]
async fn with_no_variable_the_server_serves_no_page() {
    let run = start(&[]);
    for with in [vec![], vec![("authorization", format!("Bearer {TOKEN}"))]] {
        let with: Vec<(&str, &str)> = with.iter().map(|(n, v)| (*n, v.as_str())).collect();
        let (status, headers, body) = get(&run, "/", &with).await;
        assert_ne!(status, 200, "{body}");
        assert!(!body.contains("<html"), "{body}");
        for name in HEADERS {
            assert_eq!(header(&headers, name), None, "{name}");
        }
    }
}

#[tokio::test]
async fn behind_sign_in_the_metadata_the_gate_and_the_routes_stay_the_api_and_the_page_is_open() {
    let build = Build::new();
    let w = up(&[(VAR, build.dir())], false).await;

    // The page needs no credential: it is what a person who has not signed in must be able to load.
    let r = boot_world::http().get(w.url("/")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-security-policy"], CSP);
    // An http loopback origin is development: no HSTS.
    assert!(r.headers().get("strict-transport-security").is_none());

    // The metadata of `/mcp`, its challenge and the sign-in routes are routes, not files.
    let r = boot_world::http()
        .get(w.url("/.well-known/oauth-protected-resource/mcp"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "application/json");
    assert!(r.headers().get("content-security-policy").is_none());
    let doc: serde_json::Value = r.json().await.unwrap();
    assert_eq!(doc["resource"], w.url("/mcp"));
    let r = boot_world::http()
        .post(w.url("/mcp"))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    let challenge = r.headers()["www-authenticate"].to_str().unwrap().to_owned();
    assert!(challenge.contains("resource_metadata="), "{challenge}");
    let r = boot_world::http()
        .get(w.url("/v1/session"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    assert!(r.headers().get("content-security-policy").is_none());
    let r = boot_world::http()
        .get(w.url("/v1/auth/login"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 303, "the login route is not a file");

    // And the sign-in still works through the binary that serves the page.
    let cookie = w.sign_in().await;
    let (status, me) = w.page("GET", "/v1/session", &cookie, None).await;
    assert_eq!(status, 200, "{me}");
}

#[tokio::test]
async fn an_https_public_origin_adds_hsts_to_the_page_and_to_nothing_else() {
    let build = Build::new();
    let mut vars = vec![
        (VAR, build.dir()),
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", "http://127.0.0.1:9"),
    ];
    vars.extend(CLIENT);
    let run = start(&vars);
    let (status, headers, _) = get(&run, "/", &[]).await;
    assert_eq!(status, 200);
    assert_eq!(
        header(&headers, "strict-transport-security"),
        Some("max-age=31536000")
    );
    let (_, headers, _) = get(&run, "/nothing-here.js", &[]).await;
    assert_eq!(
        header(&headers, "strict-transport-security"),
        Some("max-age=31536000"),
        "a refusal of the site is stamped too"
    );
    let (_, headers, _) = get(&run, "/v1/health", &[]).await;
    assert_eq!(header(&headers, "strict-transport-security"), None);
}
