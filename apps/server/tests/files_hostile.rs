//! ADR-0029: what the file list routes refuse. A bad page size or cursor, a name or a title that is hostile (refused and never
//! cleaned), a body that is not the shape, a request with no credential and a method the path does not have.

mod files_common;
mod mcp_common;
mod principal_world;

use files_common::*;
use principal_world::*;
use serde_json::json;

#[tokio::test]
async fn a_bad_page_size_or_cursor_is_invalid() {
    let h = files_world().await;
    make(&h, &BEA, "a", None).await;
    for q in [
        "limit=0",
        "limit=101",
        "limit=-1",
        "limit=abc",
        "limit=1e1",
        "limit=%2B5",
        "after=nonsense",
        "after=:x",
        "after=01:a",
        "after=1:a/b",
        "other=1",
        "limit=1&limit=2",
    ] {
        let (s, v) = get(&h, &BEA, &format!("/v1/files?{q}")).await;
        assert_eq!((s, code_of(&v)), (400, "invalid"), "{q}: {v}");
    }
    let (s, v) = get(&h, &BEA, "/v1/files?limit=100").await;
    assert_eq!((s, ids(&v).len()), (200, 1), "{v}");
}

#[tokio::test]
async fn hostile_names_and_titles_are_refused_and_never_cleaned() {
    let h = files_world().await;
    for name in [
        "a\u{202e}b",
        "a\u{200b}b",
        "a\u{0}b",
        "a\nb",
        "a/b",
        "a\\b",
        "..",
        ".",
        &"x".repeat(129),
    ] {
        let (s, v) = make(&h, &BEA, name, None).await;
        assert_eq!((s, code_of(&v)), (400, "invalid"), "{name:?}: {v}");
    }
    make(&h, &BEA, "ok", None).await;
    for title in [
        "",
        "   ",
        "a\u{202e}b",
        "a\u{200b}b",
        "line\nbreak",
        "tab\there",
        &"t".repeat(129),
        &"\u{1F600}".repeat(129),
    ] {
        let (s, v) = make(&h, &BEA, "t", Some(title)).await;
        assert_eq!((s, code_of(&v)), (400, "invalid"), "{title:?}: {v}");
        let (s, _, v) = ask(
            &h,
            &BEA,
            "PATCH",
            "/v1/files/ok",
            Some(json!({"title": title})),
        )
        .await;
        assert_eq!((s, code_of(&v)), (400, "invalid"), "{title:?}: {v}");
    }
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(ids(&v), ["ok"], "nothing hostile was made or kept: {v}");
    assert!(v["files"][0]["title"].is_null());
}

#[tokio::test]
async fn a_title_of_the_longest_size_and_odd_but_plain_text_is_kept_as_written() {
    let h = files_world().await;
    let long = "é".repeat(128);
    let (s, v) = make(&h, &BEA, "long", Some(&long)).await;
    assert_eq!(s, 201, "{v}");
    assert_eq!(v["file"]["title"], json!(long));
    let (s, v) = make(&h, &BEA, "emoji", Some("  <b>Hi</b> & \"quotes\" 日本語 ")).await;
    assert_eq!(s, 201, "{v}");
    assert_eq!(
        v["file"]["title"], "  <b>Hi</b> & \"quotes\" 日本語 ",
        "kept, not trimmed"
    );
}

#[tokio::test]
async fn bodies_that_are_not_the_shape_are_refused() {
    let h = files_world().await;
    for (method, path, body) in [
        ("POST", "/v1/files", json!({"file": 5})),
        ("POST", "/v1/files", json!({"title": ["a"]})),
        ("POST", "/v1/files", json!({"file": "a", "extra": 1})),
        ("PATCH", "/v1/files/a", json!({})),
        ("PATCH", "/v1/files/a", json!({"title": "x", "file": "b"})),
        ("PATCH", "/v1/files/a", json!({"title": 5})),
    ] {
        let (s, _, v) = ask(&h, &BEA, method, path, Some(body.clone())).await;
        assert_eq!(
            (s, code_of(&v)),
            (400, "invalid"),
            "{method} {path} {body}: {v}"
        );
    }
    let (s, _, v) = ask(&h, &BEA, "POST", "/v1/files", Some(json!(["file"]))).await;
    assert_eq!((s, code_of(&v)), (400, "bad_request"), "{v}");
    let (s, _, v) = ask(
        &h,
        &BEA,
        "POST",
        "/v1/files",
        Some(json!({"title": "x".repeat(2000)})),
    )
    .await;
    assert_eq!((s, code_of(&v)), (413, "too_large"), "{v}");
    let (s, v) = rest_raw(
        &h,
        &BEA,
        "POST",
        "/v1/files",
        Some(b"{not json".to_vec()),
        "application/json",
    )
    .await;
    assert_eq!((s, code_of(&v)), (400, "bad_request"), "{v}");
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert!(ids(&v).is_empty(), "{v}");
}

#[tokio::test]
async fn a_request_with_no_credential_is_401_and_a_method_that_is_not_there_is_405() {
    let h = files_world().await;
    for (m, p) in [
        ("GET", "/v1/files"),
        ("POST", "/v1/files"),
        ("PATCH", "/v1/files/a"),
        ("DELETE", "/v1/files/a"),
    ] {
        let r = reqwest::Client::new()
            .request(
                reqwest::Method::from_bytes(m.as_bytes()).unwrap(),
                format!("http://{}{p}", h.addr),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 401, "{m} {p}");
    }
    for (m, p) in [
        ("PUT", "/v1/files"),
        ("DELETE", "/v1/files"),
        ("POST", "/v1/files/a"),
        ("PUT", "/v1/files/a"),
    ] {
        let (s, _, _) = ask(&h, &BEA, m, p, Some(json!({}))).await;
        assert_eq!(s, 405, "{m} {p}");
    }
    // The snapshot route that shares the path is still there.
    make(&h, &BEA, "a", None).await;
    let (s, v) = get(&h, &BEA, "/v1/files/a").await;
    assert_eq!(
        s, 404,
        "a made file with no op is read as an empty file, as a name nobody wrote to is: {v}"
    );
    write(&h, &ALL, "a", "k1").await;
    let (s, v) = get(&h, &BEA, "/v1/files/a").await;
    assert_eq!(s, 200, "{v}");
}
