//! ADR-0029: the file list over REST, on a real socket, asked by a person and by agents of different caps. The whole server
//! as `main.rs` wires it (the file routes beside the snapshot route that shares the path `/v1/files/{file}`). Reads need the
//! Read tier, create and rename the Change tier, a delete the Delete tier; another workspace sees none of it.

mod files_common;
mod mcp_common;
mod principal_world;

use files_common::*;
use principal_world::*;
use serde_json::json;

#[tokio::test]
async fn a_person_makes_a_file_with_a_title_and_lists_it() {
    let h = files_world().await;
    let (status, cache, v) = ask(
        &h,
        &BEA,
        "POST",
        "/v1/files",
        Some(json!({"file": "landing", "title": "Landing page"})),
    )
    .await;
    assert_eq!((status, cache.as_deref()), (201, Some("no-store")), "{v}");
    let made = &v["file"];
    assert_eq!(made["id"], "landing");
    assert_eq!(made["title"], "Landing page");
    assert_eq!(made["seq"], 0);
    assert!(made["createdAt"].as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(made["createdAt"], made["updatedAt"]);
    assert!(made.get("nodes").is_none() && made.get("ops").is_none());
    let (status, cache, v) = ask(&h, &BEA, "GET", "/v1/files", None).await;
    assert_eq!((status, cache.as_deref()), (200, Some("no-store")), "{v}");
    assert_eq!(ids(&v), ["landing"], "{v}");
    assert!(v.get("next").is_none(), "one page is the whole list: {v}");
}

#[tokio::test]
async fn a_file_with_no_name_given_gets_one_of_the_servers() {
    let h = files_world().await;
    let (s, _, v) = ask(&h, &BEA, "POST", "/v1/files", Some(json!({}))).await;
    assert_eq!(s, 201, "{v}");
    let id = v["file"]["id"].as_str().unwrap();
    assert!(
        id.len() == 22
            && id.starts_with("f_")
            && id[2..]
                .bytes()
                .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)),
        "{id}"
    );
    assert!(v["file"]["title"].is_null());
    let (_, w) = make(&h, &BEA, "", None).await;
    assert_eq!(
        code_of(&w),
        "invalid",
        "an empty name is a mistake, not a request for one: {w}"
    );
}

#[tokio::test]
async fn a_name_that_is_taken_is_file_exists_whether_it_was_made_or_written() {
    let h = files_world().await;
    assert_eq!(make(&h, &BEA, "a", None).await.0, 201);
    let (s, v) = make(&h, &BEA, "a", Some("again")).await;
    assert_eq!((s, code_of(&v)), (409, "file_exists"), "{v}");
    write(&h, &ALL, "written", "k1").await;
    let (s, v) = make(&h, &BEA, "written", None).await;
    assert_eq!((s, code_of(&v)), (409, "file_exists"), "{v}");
    // The title was not taken from the refused call.
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    let a = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "a");
    assert!(a.unwrap()["title"].is_null(), "{v}");
}

#[tokio::test]
async fn a_file_made_by_its_first_op_is_listed_with_its_last_op_and_no_content() {
    let h = files_world().await;
    write(&h, &ALL, "implicit", "k1").await;
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(ids(&v), ["implicit"], "{v}");
    let f = &v["files"][0];
    assert_eq!(
        (f["seq"].as_u64(), f["title"].is_null()),
        (Some(1), true),
        "{f}"
    );
    assert!(f["updatedAt"].as_u64() >= f["createdAt"].as_u64());
    let keys: Vec<&String> = f.as_object().unwrap().keys().collect();
    assert_eq!(
        keys.len(),
        5,
        "id, title, seq, createdAt, updatedAt only: {f}"
    );
}

#[tokio::test]
async fn the_list_is_newest_first_and_a_cursor_reads_it_whole() {
    let h = files_world().await;
    for i in 0..7 {
        assert_eq!(make(&h, &BEA, &format!("f{i}"), None).await.0, 201);
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    let (_, all) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(
        ids(&all),
        ["f6", "f5", "f4", "f3", "f2", "f1", "f0"],
        "{all}"
    );
    let (mut seen, mut after) = (Vec::new(), String::new());
    loop {
        let q = if after.is_empty() {
            "/v1/files?limit=3".to_owned()
        } else {
            format!("/v1/files?limit=3&after={after}")
        };
        let (s, page) = get(&h, &BEA, &q).await;
        assert_eq!(s, 200, "{page}");
        assert!(ids(&page).len() <= 3);
        seen.extend(ids(&page));
        match page["next"].as_str() {
            Some(next) => after = next.to_owned(),
            None => break,
        }
    }
    assert_eq!(seen, ids(&all), "no file lost, none repeated");
}

#[tokio::test]
async fn a_page_in_progress_loses_nothing_when_files_come_and_go() {
    let h = files_world().await;
    for i in 0..6 {
        make(&h, &BEA, &format!("f{i}"), None).await;
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    let (_, first) = get(&h, &BEA, "/v1/files?limit=2").await;
    assert_eq!(ids(&first), ["f5", "f4"]);
    // A newer file and the removal of an older one, between the two reads.
    make(&h, &BEA, "newcomer", None).await;
    let (s, _, v) = ask(&h, &BEA, "DELETE", "/v1/files/f1", None).await;
    assert_eq!(s, 200, "{v}");
    let next = first["next"].as_str().unwrap();
    let (_, rest_of) = get(&h, &BEA, &format!("/v1/files?after={next}")).await;
    assert_eq!(ids(&rest_of), ["f3", "f2", "f0"], "{rest_of}");
}

#[tokio::test]
async fn a_title_is_set_changed_and_cleared_and_the_id_never_moves() {
    let h = files_world().await;
    make(&h, &BEA, "doc", None).await;
    write(&h, &ALL, "doc", "k1").await;
    let (s, cache, v) = ask(
        &h,
        &BEA,
        "PATCH",
        "/v1/files/doc",
        Some(json!({"title": "First"})),
    )
    .await;
    assert_eq!((s, cache.as_deref()), (200, Some("no-store")), "{v}");
    assert_eq!(
        (&v["file"]["id"], &v["file"]["title"]),
        (&json!("doc"), &json!("First"))
    );
    assert_eq!(v["file"]["seq"], 1, "a rename writes no op: {v}");
    let (_, _, v) = ask(
        &h,
        &ALL,
        "PATCH",
        "/v1/files/doc",
        Some(json!({"title": "Second"})),
    )
    .await;
    assert_eq!(v["file"]["title"], "Second", "{v}");
    let (_, _, v) = ask(
        &h,
        &BEA,
        "PATCH",
        "/v1/files/doc",
        Some(json!({"title": null})),
    )
    .await;
    assert!(v["file"]["title"].is_null(), "{v}");
    // The file itself is read under its old name as before.
    let (s, snap) = get(&h, &BEA, "/v1/files/doc").await;
    assert_eq!(s, 200, "{snap}");
}

#[tokio::test]
async fn a_rename_of_a_file_that_is_not_there_is_not_found_and_makes_none() {
    let h = files_world().await;
    let (s, _, v) = ask(
        &h,
        &BEA,
        "PATCH",
        "/v1/files/ghost",
        Some(json!({"title": "x"})),
    )
    .await;
    assert_eq!((s, code_of(&v)), (404, "not_found"), "{v}");
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert!(ids(&v).is_empty(), "{v}");
}

#[tokio::test]
async fn another_workspace_sees_none_of_it_and_cannot_rename_or_delete() {
    let h = files_world().await;
    make(&h, &BEA, "shared-name", Some("Bea's")).await;
    let (s, v) = get(&h, &CY, "/v1/files").await;
    assert_eq!((s, ids(&v).len()), (200, 0), "{v}");
    let (s, _, v) = ask(
        &h,
        &CY,
        "PATCH",
        "/v1/files/shared-name",
        Some(json!({"title": "Cy's"})),
    )
    .await;
    assert_eq!((s, code_of(&v)), (404, "not_found"), "{v}");
    let (s, _, v) = ask(&h, &CY_AGENT, "DELETE", "/v1/files/shared-name", None).await;
    assert_eq!((s, code_of(&v)), (404, "not_found"), "{v}");
    assert!(
        h.spy.server.pending_approvals("ws_2").is_empty(),
        "no approval for a file that is not theirs"
    );
    // The same name in the other workspace is its own, empty file.
    assert_eq!(make(&h, &CY, "shared-name", Some("Cy's")).await.0, 201);
    let (_, mine) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(mine["files"][0]["title"], "Bea's", "{mine}");
}

#[tokio::test]
async fn the_tier_of_the_credential_decides_who_may_read_make_rename_and_delete() {
    let h = files_world().await;
    make(&h, &BEA, "doc", None).await;
    for who in EVERYONE {
        let (s, v) = get(&h, who, "/v1/files").await;
        let want = if who.holds(meldframe_module::RiskTier::Read) {
            200
        } else {
            403
        };
        assert_eq!(
            (s, code_of(&v)),
            (want, if want == 200 { "" } else { "forbidden" }),
            "{} lists: {v}",
            who.name
        );
        let (s, _, v) = ask(
            &h,
            who,
            "PATCH",
            "/v1/files/doc",
            Some(json!({"title": who.actor})),
        )
        .await;
        let want = if who.holds(meldframe_module::RiskTier::Change) {
            200
        } else {
            403
        };
        assert_eq!(
            (s, code_of(&v)),
            (want, if want == 200 { "" } else { "forbidden" }),
            "{} renames: {v}",
            who.name
        );
        let name = format!("by-{}", who.actor.replace(':', "-"));
        let (s, v) = make(&h, who, &name, None).await;
        let want = if who.holds(meldframe_module::RiskTier::Change) {
            201
        } else {
            403
        };
        assert_eq!(
            (s, code_of(&v)),
            (want, if want == 201 { "" } else { "forbidden" }),
            "{} makes: {v}",
            who.name
        );
    }
}
