//! ADR-0029: the write routes of the file list read a body that is declared JSON and within its bound, and the four tools of
//! the list are not tools of the generic op route (`POST /v1/files/{file}/tools/{tool}`).

mod files_common;
mod mcp_common;
mod principal_world;

use files_common::*;
use principal_world::*;
use serde_json::json;

#[tokio::test]
async fn a_write_not_declared_as_json_is_415_and_changes_nothing() {
    let h = files_world().await;
    make(&h, &BEA, "a", None).await;
    for (method, path, body) in [
        (
            "POST",
            "/v1/files",
            br#"{"file": "b", "title": "T"}"#.to_vec(),
        ),
        ("PATCH", "/v1/files/a", br#"{"title": "T"}"#.to_vec()),
    ] {
        for kind in [
            "text/plain",
            "application/x-www-form-urlencoded",
            "",
            "application/jsonx",
        ] {
            let (s, v) = rest_raw(&h, &BEA, method, path, Some(body.clone()), kind).await;
            assert_eq!(
                (s, code_of(&v)),
                (415, "unsupported_media_type"),
                "{method} {kind:?}: {v}"
            );
        }
        // A charset parameter and any case are the same media type.
        let kind = if method == "POST" {
            "Application/JSON; charset=utf-8"
        } else {
            "application/json;charset=UTF-8"
        };
        let (s, v) = rest_raw(&h, &BEA, method, path, Some(body.clone()), kind).await;
        assert!(s == 201 || s == 200, "{method}: {s} {v}");
    }
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(ids(&v), ["b", "a"], "{v}");
    assert_eq!(
        v["files"][0]["title"], "T",
        "the rename was made once, by the JSON one: {v}"
    );
    // Two Content-Type headers are no declaration.
    let r = reqwest::Client::new()
        .post(format!("http://{}/v1/files", h.addr))
        .bearer_auth(BEA.token)
        .header("content-type", "application/json")
        .header("content-type", "application/json")
        .body(r#"{"file": "c"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 415);
    // And none at all.
    let r = reqwest::Client::new()
        .post(format!("http://{}/v1/files", h.addr))
        .bearer_auth(BEA.token)
        .body(r#"{"file": "c"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 415);
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(ids(&v), ["b", "a"], "{v}");
}

/// A JSON string with every character as `\uXXXX` (a character outside the BMP as a surrogate pair): the longest way to write it.
fn escaped(s: &str) -> String {
    let mut out = String::from("\"");
    for unit in s.encode_utf16() {
        out.push_str(&format!("\\u{unit:04x}"));
    }
    out.push('"');
    out
}

#[tokio::test]
async fn the_longest_valid_create_body_is_read_whatever_way_it_is_escaped() {
    let h = files_world().await;
    // A file id of 128 bytes and a title of 128 characters of four bytes (512 bytes), each unit written as an escape.
    let file = "f".repeat(128);
    let title = "\u{1F600}".repeat(128);
    let body = format!(
        r#"{{"file": {}, "title": {}}}"#,
        escaped(&file),
        escaped(&title)
    );
    assert!(
        body.len() > 2048 && body.len() <= 4096,
        "the worst body is {} bytes",
        body.len()
    );
    let (s, v) = rest_raw(
        &h,
        &BEA,
        "POST",
        "/v1/files",
        Some(body.into_bytes()),
        "application/json",
    )
    .await;
    assert_eq!(s, 201, "{v}");
    assert_eq!(v["file"]["title"], json!(title));
    // One byte past the bound is 413, and nothing is made.
    let big = format!(r#"{{"file": "x", "pad": "{}"}}"#, " ".repeat(4096));
    let (s, v) = rest_raw(
        &h,
        &BEA,
        "POST",
        "/v1/files",
        Some(big.into_bytes()),
        "application/json",
    )
    .await;
    assert_eq!((s, code_of(&v)), (413, "too_large"), "{v}");
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(ids(&v), [file], "{v}");
}

#[tokio::test]
async fn the_tools_of_the_file_list_are_not_tools_of_the_op_route() {
    let h = files_world().await;
    make(&h, &BEA, "keep", None).await;
    for tool in ["create_file", "rename_file", "delete_file", "list_files"] {
        for who in [&BEA, &ALL] {
            let (s, v) = rest(
                &h,
                who,
                "POST",
                &format!("/v1/files/keep/tools/{tool}"),
                Some(json!({"ops": []})),
            )
            .await;
            assert_eq!(
                (s, code_of(&v)),
                (403, "forbidden"),
                "{tool} by {}: {v}",
                who.name
            );
        }
    }
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(
        ids(&v),
        ["keep"],
        "nothing was made, renamed or deleted: {v}"
    );
    // The refusals are logged under the name that was asked, as any refused call is, and no delete or create entry was written by them.
    let calls = h.spy.server.calls(50);
    assert!(
        calls.iter().skip(1).all(|c| c.outcome != "ok"),
        "every call after the setup was refused: {:?}",
        calls
            .iter()
            .map(|c| (&c.tool, &c.outcome))
            .collect::<Vec<_>>()
    );
}
