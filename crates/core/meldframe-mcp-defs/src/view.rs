//! What the read tools say: the tree, the nodes and the changes, as JSON. Pure: no server, no IO.

use meldframe_host::StoredOp;
use meldframe_host::batch::{command_name, touches};
use meldframe_protocol::{Node, Variables};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// The last op that touched each node, from a window of the log.
pub type Last = HashMap<String, (u64, String)>;

/// For each node id, the newest of `ops` that touched it (`ops` are in sequence order).
pub fn last_touch(ops: &[StoredOp]) -> Last {
    let mut last = Last::new();
    for op in ops {
        for id in touches(&op.command) {
            last.insert(id, (op.seq, op.actor.clone()));
        }
    }
    last
}

fn kind(n: &Node) -> Value {
    serde_json::to_value(n.kind).unwrap_or(Value::Null)
}

/// Why `tree_page` could not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeError {
    /// `limit` is out of bounds, or `after` is not a node of this listing.
    Invalid(String),
}

/// One page of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct TreePage {
    /// The nodes of the page as a forest. The nodes on the top of the page whose parent is not on it carry
    /// `parentId` (the first page has none: its top nodes are the roots of the file).
    pub roots: Vec<Value>,
    /// How many nodes the whole listing holds (the nodes down to `max_depth`, not only this page).
    pub total: usize,
    /// The id to pass as `after` for the following page, or `None` at the end.
    pub next: Option<String>,
}

/// The arguments of a page, checked alone so that a tool can refuse them before it reads the file.
pub fn check_page(limit: Option<usize>, after: Option<&str>) -> Result<(), TreeError> {
    let limit = limit.unwrap_or(crate::TREE_PAGE_DEFAULT);
    if !(1..=crate::MAX_TREE_PAGE).contains(&limit) || after.is_some_and(|a| a.chars().count() > 64)
    {
        return Err(TreeError::Invalid(format!(
            "limit is 1 to {}; after is at most 64 characters",
            crate::MAX_TREE_PAGE
        )));
    }
    Ok(())
}

/// A page of the nodes as a forest: roots first, children under their parent in sibling order `(pos, id)`. A node
/// whose parent is not in the file is listed as a root, so no node is lost. `max_depth` stops the descent (0 lists
/// only the roots). The nodes are put in pre-order (a node, then its children in order, then the next sibling) and
/// a page is `limit` of them (1 to [`crate::MAX_TREE_PAGE`], default [`crate::TREE_PAGE_DEFAULT`]) after the node
/// `after`, so one call lists, and builds the JSON of, at most a page, whatever the size of the file (the order of all the
/// nodes is still worked out on each call, so the cost of a call follows the file and the size of its answer does not). A node whose children are
/// cut by the end of the page lists the children that fit and says how many it has in `childCount`; the rest is on
/// the next page.
pub fn tree_page(
    nodes: &[Node],
    last: &Last,
    max_depth: Option<usize>,
    limit: Option<usize>,
    after: Option<&str>,
) -> Result<TreePage, TreeError> {
    check_page(limit, after)?;
    let limit = limit.unwrap_or(crate::TREE_PAGE_DEFAULT);
    let ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let mut kids: HashMap<Option<&str>, Vec<&Node>> = HashMap::new();
    for n in nodes {
        let parent = n.parent_id.as_deref().filter(|p| ids.contains(p));
        kids.entry(parent).or_default().push(n);
    }
    for list in kids.values_mut() {
        list.sort_by(|a, b| (&a.pos, &a.id).cmp(&(&b.pos, &b.id)));
    }
    let order = pre_order(&kids, max_depth);
    let start = match after {
        None => 0,
        Some(id) => {
            1 + order.iter().position(|(n, _)| n.id == id).ok_or_else(|| {
                TreeError::Invalid(
                    "after is not a node of this listing; start again without it".into(),
                )
            })?
        }
    };
    let window = &order[start.min(order.len())..];
    let window = &window[..limit.min(window.len())];
    let next = (start + window.len() < order.len())
        .then(|| window.last().map(|(n, _)| n.id.clone()))
        .flatten();
    Ok(TreePage {
        roots: forest(window, &kids, last, max_depth),
        total: order.len(),
        next,
    })
}

/// Every node down to `max_depth` in pre-order with its depth, without recursion.
fn pre_order<'a>(
    kids: &HashMap<Option<&'a str>, Vec<&'a Node>>,
    max_depth: Option<usize>,
) -> Vec<(&'a Node, usize)> {
    let mut out = Vec::new();
    let mut stack: Vec<(&Node, usize)> = kids
        .get(&None)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .rev()
        .map(|n| (*n, 0))
        .collect();
    while let Some((n, depth)) = stack.pop() {
        out.push((n, depth));
        if max_depth.is_none_or(|m| depth < m) {
            let below = kids
                .get(&Some(n.id.as_str()))
                .map_or(&[][..], Vec::as_slice);
            stack.extend(below.iter().rev().map(|c| (*c, depth + 1)));
        }
    }
    out
}

/// The nodes of a window of the pre-order, nested under their parents when the parent is in the window too.
fn forest(
    window: &[(&Node, usize)],
    kids: &HashMap<Option<&str>, Vec<&Node>>,
    last: &Last,
    max_depth: Option<usize>,
) -> Vec<Value> {
    let index: HashMap<&str, usize> = window
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.id.as_str(), i))
        .collect();
    let mut tops = Vec::new();
    let mut under: Vec<Vec<usize>> = vec![Vec::new(); window.len()];
    for (i, (n, _)) in window.iter().enumerate() {
        match n.parent_id.as_deref().and_then(|p| index.get(p)) {
            Some(&p) => under[p].push(i),
            None => tops.push(i),
        }
    }
    tops.into_iter()
        .map(|i| {
            let mut v = entry(i, window, &under, kids, last, max_depth);
            // The top of a page whose parent is on an earlier page says where it belongs.
            if let Some(parent) = window[i].0.parent_id.as_deref()
                && kids.contains_key(&Some(parent))
            {
                v["parentId"] = json!(parent);
            }
            v
        })
        .collect()
}

fn entry(
    i: usize,
    window: &[(&Node, usize)],
    under: &[Vec<usize>],
    kids: &HashMap<Option<&str>, Vec<&Node>>,
    last: &Last,
    max_depth: Option<usize>,
) -> Value {
    let (n, depth) = window[i];
    let mut v = json!({"id": n.id, "name": n.name, "kind": kind(n),
        "x": n.x, "y": n.y, "w": n.w, "h": n.h});
    if let Some((seq, actor)) = last.get(&n.id) {
        v["lastSeq"] = json!(seq);
        v["lastActor"] = json!(actor);
    }
    let count = kids.get(&Some(n.id.as_str())).map_or(0, Vec::len);
    v["childCount"] = json!(count);
    if max_depth.is_none_or(|m| depth < m) {
        v["children"] = Value::Array(
            under[i]
                .iter()
                .map(|&c| entry(c, window, under, kids, last, max_depth))
                .collect(),
        );
    }
    v
}

/// The full data of the nodes with these ids, and the ids that are not in the file.
pub fn nodes(all: &[Node], ids: &[String]) -> (Vec<Value>, Vec<String>) {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for id in ids {
        match all.iter().find(|n| n.id == *id) {
            Some(n) => found.push(node(n)),
            None => missing.push(id.clone()),
        }
    }
    (found, missing)
}

/// One node's full data.
pub fn node(n: &Node) -> Value {
    serde_json::to_value(n).unwrap_or(Value::Null)
}

/// The ops of `ops` that touched `node_id`, as `{seq, actor, command}`.
pub fn changes_of(ops: &[StoredOp], node_id: &str) -> Vec<Value> {
    ops.iter()
        .filter(|o| touches(&o.command).iter().any(|id| id == node_id))
        .map(|o| json!({"seq": o.seq, "actor": o.actor, "command": command_name(&o.command)}))
        .collect()
}

/// Why `variables` could not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariablesError {
    /// The collection id is not in the file.
    NoCollection,
    /// An argument is out of bounds, or `after` is not one of the variables that match.
    Invalid(String),
}

/// The collections of a file and a page of its variables, in the order they were added. `collection` and `prefix`
/// narrow the variables; at most `limit` (1 to [`crate::MAX_VARIABLES_PAGE`], default 100) are listed, after the
/// variable `after`. `next` is the id to pass as `after` for the following page, or null at the end.
pub fn variables(
    vars: &Variables,
    (collection, prefix, after): (Option<&str>, Option<&str>, Option<&str>),
    limit: Option<usize>,
) -> Result<Value, VariablesError> {
    let limit = limit.unwrap_or(100);
    let long = |s: Option<&str>, max: usize| s.is_some_and(|s| s.chars().count() > max);
    if !(1..=crate::MAX_VARIABLES_PAGE).contains(&limit)
        || long(collection, 64)
        || long(after, 64)
        || long(prefix, 256)
    {
        return Err(VariablesError::Invalid(format!(
            "limit is 1 to {}; collection and after are at most 64 characters, prefix at most 256",
            crate::MAX_VARIABLES_PAGE
        )));
    }
    if collection.is_some_and(|c| vars.collection(c).is_none()) {
        return Err(VariablesError::NoCollection);
    }
    let matching: Vec<_> = vars
        .variables
        .iter()
        .filter(|v| collection.is_none_or(|c| v.collection == c))
        .filter(|v| prefix.is_none_or(|p| v.name.starts_with(p)))
        .collect();
    let start = match after {
        None => 0,
        Some(id) => {
            1 + matching.iter().position(|v| v.id == id).ok_or_else(|| {
                VariablesError::Invalid(
                    "after is not a variable that matches this call; start again without it".into(),
                )
            })?
        }
    };
    let page: Vec<Value> = matching
        .iter()
        .skip(start)
        .take(limit)
        .map(|v| json!({"id": v.id, "collection": v.collection, "name": v.name, "type": v.kind, "values": v.values}))
        .collect();
    let next = (start + page.len() < matching.len())
        .then(|| page.last().map(|v| v["id"].clone()))
        .flatten()
        .unwrap_or(Value::Null);
    let collections: Vec<Value> = vars
        .collections
        .iter()
        .map(|c| {
            let count = vars
                .variables
                .iter()
                .filter(|v| v.collection == c.id)
                .count();
            json!({"id": c.id, "name": c.name, "modes": c.modes, "variables": count})
        })
        .collect();
    Ok(
        json!({"collections": collections, "variables": page, "total": matching.len(), "next": next}),
    )
}
