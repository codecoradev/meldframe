//! `get_tree` never answers with the whole file: a call lists a page of the pre-order (at most 5,000 nodes, 1,000
//! unless `limit` says otherwise) and says how to read on, so the answer for a 20,000 node file has a bound.

#[path = "mcp_common/mod.rs"]
mod common;
use common::*;
use serde_json::{Value, json};

/// One frame `root` with `n - 1` rectangles under it, written 100 commands at a time.
async fn fill(c: &Client, file: &str, n: usize) {
    let mut cmds = vec![
        json!({"type": "addNode", "node": {"id": "root", "type": "frame", "name": "Root", "w": 800, "h": 400}}),
    ];
    cmds.extend((1..n).map(|i| {
        json!({"type": "addNode", "node": {"id": format!("r{i:05}"), "type": "rect", "name": format!("Card {i}"),
            "parentId": "root", "w": 10, "h": 10}})
    }));
    for (i, chunk) in cmds.chunks(100).enumerate() {
        let r = call(
            c,
            "apply_commands",
            json!({"file": file, "idempotencyKey": format!("fill-{i}"), "commands": chunk}),
        )
        .await;
        assert!(!r.is_error, "{}", r.body);
    }
}

fn listed(roots: &Value, out: &mut Vec<String>) {
    for n in roots.as_array().unwrap() {
        out.push(n["id"].as_str().unwrap().to_owned());
        if let Some(c) = n.get("children") {
            listed(c, out);
        }
    }
}

fn ids(t: &Value) -> Vec<String> {
    let mut out = Vec::new();
    listed(&t["roots"], &mut out);
    out
}

#[tokio::test]
async fn a_small_file_reads_whole_with_the_page_fields_that_say_so() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    fill(&c, "f", 30).await;
    let t = call(&c, "get_tree", json!({"file": "f"})).await;
    assert!(!t.is_error, "{}", t.body);
    assert_eq!(t.body["total"], 30);
    assert_eq!(t.body["truncated"], false);
    assert!(t.body["next"].is_null());
    assert_eq!(ids(&t.body).len(), 30);
    // The shape the clients read is unchanged: roots, with children nested under their parent.
    assert_eq!(t.body["roots"][0]["id"], "root");
    assert_eq!(t.body["roots"][0]["childCount"], 29);
    // A file that does not exist yet is empty, not truncated.
    let none = call(&c, "get_tree", json!({"file": "nothing"})).await;
    assert_eq!(none.body["total"], 0);
    assert_eq!(none.body["truncated"], false);
}

#[tokio::test]
async fn a_file_over_the_default_page_is_cut_and_read_on_with_next() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    fill(&c, "big", 1_150).await;
    let first = call(&c, "get_tree", json!({"file": "big"})).await;
    assert!(!first.is_error, "{}", first.body);
    assert_eq!(first.body["total"], 1_150);
    assert_eq!(first.body["truncated"], true);
    assert_eq!(ids(&first.body).len(), 1_000);
    let next = first.body["next"].as_str().unwrap().to_owned();
    assert_eq!(&next, ids(&first.body).last().unwrap());
    let second = call(&c, "get_tree", json!({"file": "big", "after": next})).await;
    assert_eq!(second.body["truncated"], false);
    assert!(second.body["next"].is_null());
    // Every page carries the file's seq, so a client can tell that the file changed between two pages.
    assert!(first.body["seq"].as_u64().is_some_and(|n| n >= 12));
    assert_eq!(first.body["seq"], second.body["seq"]);
    let (mut all, rest) = (ids(&first.body), ids(&second.body));
    assert_eq!(rest.len(), 150);
    // The top of the second page says whose child it is.
    assert_eq!(second.body["roots"][0]["parentId"], "root");
    all.extend(rest);
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 1_150, "every node once");
    // The warnings keep their own bound whatever the page.
    assert!(first.body["warnings"].as_array().unwrap().len() <= 100);
}

#[tokio::test]
async fn limit_and_after_are_checked_and_a_page_is_bounded_in_bytes() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    fill(&c, "f", 300).await;
    let page = call(&c, "get_tree", json!({"file": "f", "limit": 50})).await;
    assert_eq!(ids(&page.body).len(), 50);
    assert_eq!(page.body["total"], 300);
    assert!(page.body.to_string().len() < 64 * 1024, "a page of 50");
    for bad in [
        json!({"limit": 0}),
        json!({"limit": 5_001}),
        json!({"after": "nope"}),
        json!({"after": "x".repeat(65)}),
    ] {
        let mut a = bad.as_object().unwrap().clone();
        a.insert("file".into(), json!("f"));
        let r = call(&c, "get_tree", Value::Object(a)).await;
        assert!(r.is_error, "{bad}");
        assert!(
            ["invalid", "bad_request"].contains(&r.body["error"]["code"].as_str().unwrap()),
            "{}",
            r.body
        );
    }
    let all = call(&c, "get_tree", json!({"file": "f", "limit": 5_000})).await;
    assert_eq!(ids(&all.body).len(), 300);
    assert_eq!(all.body["truncated"], false);
}

#[tokio::test]
async fn the_tool_text_and_schema_name_the_page() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    let tools = c.list_all_tools().await.expect("tools");
    let t = tools.iter().find(|t| t.name == "get_tree").unwrap();
    let d = t.description.clone().unwrap_or_default();
    for word in [
        "limit",
        "after",
        "next",
        "truncated",
        "total",
        "parentId",
        "compare seq",
    ] {
        assert!(d.contains(word), "{word} is not in: {d}");
    }
    let schema = serde_json::to_value(&t.input_schema).unwrap();
    assert_eq!(schema["properties"]["limit"]["maximum"], 5_000);
    assert_eq!(schema["properties"]["limit"]["default"], 1_000);
    assert!(schema["properties"]["after"].is_object());
}
