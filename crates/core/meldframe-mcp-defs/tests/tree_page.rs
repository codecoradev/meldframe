//! The page of the tree `get_tree` answers with: a window of the pre-order, never the whole file.

use meldframe_mcp_defs::view::{self, Last, TreeError};
use meldframe_mcp_defs::{MAX_TREE_PAGE, TREE_PAGE_DEFAULT};
use meldframe_protocol::Node;
use serde_json::Value;

fn node(id: &str, parent: Option<&str>, pos: &str) -> Node {
    let mut v = serde_json::json!({"id": id, "type": "frame", "name": id, "pos": pos});
    if let Some(p) = parent {
        v["parentId"] = Value::String(p.into());
    }
    serde_json::from_value(v).unwrap()
}

/// `a` with children `a1 a2 a3`, `a2` with children `a2x a2y`, and a second root `b` with a child `b1`.
fn forest() -> Vec<Node> {
    vec![
        node("b1", Some("b"), "a0"),
        node("a2y", Some("a2"), "a1"),
        node("a", None, "a0"),
        node("b", None, "a1"),
        node("a3", Some("a"), "a2"),
        node("a1", Some("a"), "a0"),
        node("a2", Some("a"), "a1"),
        node("a2x", Some("a2"), "a0"),
    ]
}

fn ids(v: &Value, out: &mut Vec<String>) {
    for n in v.as_array().unwrap() {
        out.push(n["id"].as_str().unwrap().into());
        if let Some(c) = n.get("children") {
            ids(c, out);
        }
    }
}

fn listed(roots: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    ids(&Value::Array(roots.to_vec()), &mut out);
    out
}

#[test]
fn the_defaults_and_the_cap_are_what_the_tool_text_says() {
    assert_eq!(TREE_PAGE_DEFAULT, 1_000);
    assert_eq!(MAX_TREE_PAGE, 5_000);
}

#[test]
fn a_file_that_fits_one_page_is_the_whole_forest_in_sibling_order() {
    let page = view::tree_page(&forest(), &Last::new(), None, None, None).unwrap();
    assert_eq!(page.total, 8);
    assert!(page.next.is_none());
    assert_eq!(
        listed(&page.roots),
        ["a", "a1", "a2", "a2x", "a2y", "a3", "b", "b1"]
    );
    // The roots are the nodes with no parent, and carry no parentId.
    assert_eq!(page.roots.len(), 2);
    assert!(page.roots.iter().all(|r| r.get("parentId").is_none()));
    assert_eq!(page.roots[0]["childCount"], 3);
}

#[test]
fn a_page_is_a_window_of_the_pre_order_and_next_carries_on_after_its_last_node() {
    let nodes = forest();
    let first = view::tree_page(&nodes, &Last::new(), None, Some(3), None).unwrap();
    assert_eq!(listed(&first.roots), ["a", "a1", "a2"]);
    assert_eq!(first.next.as_deref(), Some("a2"));
    assert_eq!(first.total, 8);
    // a2 was cut off from its children: childCount still says how many it has.
    let a2 = &first.roots[0]["children"][1];
    assert_eq!(a2["childCount"], 2);
    assert_eq!(a2["children"], serde_json::json!([]));

    let second =
        view::tree_page(&nodes, &Last::new(), None, Some(3), first.next.as_deref()).unwrap();
    assert_eq!(listed(&second.roots), ["a2x", "a2y", "a3"]);
    // The top of a later page names the parent that is on an earlier page.
    assert_eq!(second.roots[0]["parentId"], "a2");
    assert_eq!(second.roots[1]["parentId"], "a2");
    assert_eq!(second.roots[2]["parentId"], "a");
    assert_eq!(second.next.as_deref(), Some("a3"));

    let third =
        view::tree_page(&nodes, &Last::new(), None, Some(3), second.next.as_deref()).unwrap();
    assert_eq!(listed(&third.roots), ["b", "b1"]);
    assert!(third.roots[0].get("parentId").is_none());
    assert!(third.next.is_none());
}

#[test]
fn the_pages_together_list_every_node_once_whatever_the_page_size() {
    let nodes = forest();
    let whole = listed(
        &view::tree_page(&nodes, &Last::new(), None, None, None)
            .unwrap()
            .roots,
    );
    for limit in 1..=9 {
        let (mut all, mut after) = (Vec::new(), None::<String>);
        loop {
            let page =
                view::tree_page(&nodes, &Last::new(), None, Some(limit), after.as_deref()).unwrap();
            assert!(listed(&page.roots).len() <= limit);
            all.extend(listed(&page.roots));
            match page.next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
        assert_eq!(all, whole, "limit {limit}");
    }
}

#[test]
fn max_depth_narrows_what_total_counts() {
    let nodes = forest();
    let roots_only = view::tree_page(&nodes, &Last::new(), Some(0), None, None).unwrap();
    assert_eq!(roots_only.total, 2);
    assert_eq!(listed(&roots_only.roots), ["a", "b"]);
    assert!(roots_only.roots[0].get("children").is_none());
    let two = view::tree_page(&nodes, &Last::new(), Some(1), None, None).unwrap();
    assert_eq!(two.total, 6);
}

#[test]
fn a_limit_outside_one_to_the_cap_and_an_unknown_after_are_refused() {
    let nodes = forest();
    for bad in [0, MAX_TREE_PAGE + 1, usize::MAX] {
        let err = view::tree_page(&nodes, &Last::new(), None, Some(bad), None).unwrap_err();
        assert!(matches!(err, TreeError::Invalid(_)), "{bad}");
    }
    assert!(view::tree_page(&nodes, &Last::new(), None, Some(MAX_TREE_PAGE), None).is_ok());
    let err = view::tree_page(&nodes, &Last::new(), None, None, Some("nope")).unwrap_err();
    assert!(matches!(err, TreeError::Invalid(_)));
    let long = "x".repeat(65);
    let err = view::tree_page(&nodes, &Last::new(), None, None, Some(&long)).unwrap_err();
    assert!(matches!(err, TreeError::Invalid(_)));
    // After the last node there is nothing left, and that is an empty page and not an error.
    let end = view::tree_page(&nodes, &Last::new(), None, None, Some("b1")).unwrap();
    assert!(end.roots.is_empty() && end.next.is_none());
}

#[test]
fn a_node_whose_parent_is_not_in_the_file_is_listed_as_a_root() {
    let nodes = vec![node("lost", Some("gone"), "a0"), node("r", None, "a1")];
    let page = view::tree_page(&nodes, &Last::new(), None, None, None).unwrap();
    assert_eq!(listed(&page.roots), ["lost", "r"]);
    assert!(page.roots.iter().all(|r| r.get("parentId").is_none()));
}

#[test]
fn a_page_of_a_deep_file_is_built_without_recursion_over_the_whole_file() {
    // A chain of 5,000 nested nodes and a page of 100 of them from the middle.
    let nodes: Vec<Node> = (0..5_000)
        .map(|i| {
            node(
                &format!("n{i}"),
                (i > 0).then(|| format!("n{}", i - 1)).as_deref(),
                "a0",
            )
        })
        .collect();
    let page = view::tree_page(&nodes, &Last::new(), None, Some(100), Some("n2000")).unwrap();
    assert_eq!(page.total, 5_000);
    assert_eq!(listed(&page.roots).len(), 100);
    assert_eq!(page.roots[0]["id"], "n2001");
    assert_eq!(page.roots[0]["parentId"], "n2000");
}
