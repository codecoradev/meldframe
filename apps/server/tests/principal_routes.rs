//! ADR-0022, slice 15a: every tool route reads the principal. The whole server as `main.rs` wires it, on a real socket,
//! asked by a person and by agents with different caps, over a real MCP client and over REST: a tool of a tier is let
//! through for a caller whose credential holds the tier and refused with `forbidden` for one whose does not. The review
//! setter and the checkpoint routes ask for a person as well (slice 14: the kind of the principal), so an agent with every
//! tier is refused on them. A read-only list keeps its rule.

mod mcp_common;
mod principal_world;

use mcp_common::*;
use meldframe_module::RiskTier;
use principal_world::*;
use serde_json::{Value, json};

const CSS: &str = ":root{--brand:#ff0000}";

/// A style sheet whose variable is named for the caller, so that no two imports of a run clash.
fn css_for(key: &str) -> String {
    format!(":root{{--c-{}:#ff0000}}", slug(key))
}

fn slug(key: &str) -> String {
    key.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}
const HTML: &str = "<div style=\"width:100px;height:40px;background:#eeeeee\">Hi</div>";

/// A PNG the asset store takes: the signature and anything after it.
fn png() -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend_from_slice(b"slice-15a");
    v
}

fn b64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// One MCP tool and the arguments of a call that would be let through (the key is new for each caller).
struct Tool {
    label: &'static str,
    name: &'static str,
    tier: RiskTier,
    /// A call that cannot finish for a reason of its own (no editor is connected to take a capture).
    ends_in_its_own_code: bool,
    /// The tool reads the file for the caller before it writes (to place a frame, to find the frame to copy), and that
    /// read is a Read call of the caller, so the credential needs the Read tier as well.
    reads_file: bool,
    args: fn(&str) -> Value,
}

fn tools() -> Vec<Tool> {
    vec![
        Tool {
            label: "get_tree",
            name: "get_tree",
            tier: RiskTier::Read,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |_| json!({"file": "f"}),
        },
        Tool {
            label: "get_nodes",
            name: "get_nodes",
            tier: RiskTier::Read,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |_| json!({"file": "f", "ids": ["hero"]}),
        },
        Tool {
            label: "capture",
            name: "capture",
            tier: RiskTier::Read,
            ends_in_its_own_code: true,
            reads_file: false,
            args: |_| json!({"file": "f", "nodeId": "hero"}),
        },
        Tool {
            label: "export_frame",
            name: "export_frame",
            tier: RiskTier::Read,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |_| json!({"file": "f", "frame": "hero"}),
        },
        Tool {
            label: "get_batches",
            name: "get_batches",
            tier: RiskTier::Read,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |_| json!({"file": "f"}),
        },
        Tool {
            label: "design_review list",
            name: "design_review",
            tier: RiskTier::Read,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |_| json!({"file": "f", "action": "list"}),
        },
        Tool {
            label: "apply_commands",
            name: "apply_commands",
            tier: RiskTier::Change,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |k| json!({"file": "f", "idempotencyKey": k, "commands": [frame(&format!("fr-{k}"), "F")]}),
        },
        Tool {
            label: "upload_asset",
            name: "upload_asset",
            tier: RiskTier::Change,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |_| json!({"data": b64(&png())}),
        },
        Tool {
            label: "import_tokens",
            name: "import_tokens",
            tier: RiskTier::Change,
            ends_in_its_own_code: false,
            reads_file: false,
            // An import adds and does not update, so each caller imports into a file of its own.
            args: |k| json!({"file": format!("imp-{}", slug(k)), "css": css_for(k), "idempotencyKey": k}),
        },
        Tool {
            label: "import_html",
            name: "import_html",
            tier: RiskTier::Change,
            ends_in_its_own_code: false,
            reads_file: true,
            args: |k| json!({"file": "f", "html": HTML, "idempotencyKey": k}),
        },
        Tool {
            label: "design_review add",
            name: "design_review",
            tier: RiskTier::Change,
            ends_in_its_own_code: false,
            reads_file: false,
            args: |_| json!({"file": "f", "action": "add", "items": ["tighten the spacing"]}),
        },
        Tool {
            label: "make_variant",
            name: "make_variant",
            tier: RiskTier::Change,
            ends_in_its_own_code: false,
            reads_file: true,
            args: |k| json!({"file": "f", "id": "hero", "idempotencyKey": k}),
        },
    ]
}

/// A file `f` with a frame `hero` that has a text in it, and batch 1 with a note, written by an agent that may.
async fn seed(h: &Harness) {
    let c = connect(h, ALL.token).await;
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "f", "idempotencyKey": "seed", "note": "seed",
               "commands": [frame("hero", "Hero"), text("title", "hero", "hi")]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
}

#[tokio::test]
async fn every_mcp_tool_is_let_through_for_a_credential_that_holds_its_tier_and_refused_for_one_that_does_not()
 {
    let h = world().await;
    seed(&h).await;
    let mut failures = Vec::new();
    for who in EVERYONE {
        let c = connect(&h, who.token).await;
        for t in tools() {
            let key = format!("{}-{}", t.label.replace(' ', "-"), who.actor);
            let r = call(&c, t.name, (t.args)(&key)).await;
            let code = code_of(&r.body);
            let held = who.holds(t.tier) && (!t.reads_file || who.holds(RiskTier::Read));
            let ok = if !held {
                r.is_error && code == "forbidden"
            } else if t.ends_in_its_own_code {
                r.is_error && code != "forbidden"
            } else {
                !r.is_error
            };
            if !ok {
                failures.push(format!(
                    "{} calling {} ({:?}): held {held}, got error {} code {code:?} {}",
                    who.name, t.label, t.tier, r.is_error, r.body
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn a_refused_mcp_call_writes_nothing_and_reads_nothing() {
    let h = world().await;
    seed(&h).await;
    let before = h
        .spy
        .server
        .with_server(|s| s.with_room("ws_1", "f", |r| r.nodes().len()));
    let c = connect(&h, READER.token).await;
    for t in tools().iter().filter(|t| t.tier == RiskTier::Change) {
        let r = call(&c, t.name, (t.args)("k-reader")).await;
        assert_eq!(code_of(&r.body), "forbidden", "{}", t.label);
    }
    let after = h
        .spy
        .server
        .with_server(|s| s.with_room("ws_1", "f", |r| r.nodes().len()));
    assert_eq!(before, after, "the read-capped agent changed the file");
    // A credential with no tier at all reads nothing either, not even the tree.
    let n = connect(&h, NOBODY.token).await;
    let r = call(&n, "get_tree", json!({"file": "f"})).await;
    assert_eq!(code_of(&r.body), "forbidden", "{}", r.body);
}

#[tokio::test]
async fn the_refusal_names_the_tier_and_is_in_the_call_log_under_the_actor() {
    let h = world().await;
    seed(&h).await;
    let c = connect(&h, READER.token).await;
    let r = call(
        &c,
        "import_tokens",
        json!({"file": "f", "css": CSS, "idempotencyKey": "k"}),
    )
    .await;
    assert_eq!(code_of(&r.body), "forbidden");
    let log = h.spy.server.calls(200);
    let mine: Vec<_> = log.iter().filter(|e| e.actor == READER.actor).collect();
    assert!(
        mine.iter()
            .any(|e| e.tool == "import_tokens" && e.outcome == "forbidden"),
        "{mine:?}"
    );
}

/// A REST request: its name, `METHOD path`, the body, the content type and whether the caller may make it.
type Case = (&'static str, String, Option<Vec<u8>>, &'static str, bool);

/// The REST routes that ask the registry's policy: a write by the credential's cap, and the Read of a checkpoint state.
#[tokio::test]
async fn the_rest_routes_read_the_principal_too() {
    let h = world().await;
    seed(&h).await;
    let (status, made) = rest(
        &h,
        &BEA,
        "POST",
        "/v1/files/f/checkpoints",
        Some(json!({"key": "k-first", "kind": "manual", "label": "first"})),
    )
    .await;
    assert_eq!(status, 200, "{made}");
    let n = made["checkpoint"]["n"].as_u64().unwrap();
    let mut failures = Vec::new();
    for who in EVERYONE {
        let change = who.holds(RiskTier::Change);
        let read = who.holds(RiskTier::Read);
        // The create reads the head of the file first, so it needs the Read tier as well as the Change tier, and a
        // person: an agent never makes a checkpoint, and never sets a review state, whatever tiers it holds.
        let person = who.is_person();
        let create = person && change && read;
        let cases: [Case; 4] = [
            (
                "asset upload",
                "POST /v1/assets".into(),
                Some(png()),
                "application/octet-stream",
                change,
            ),
            (
                "review setter",
                "PUT /v1/files/f/batches/1/review".into(),
                Some(br#"{"state":"accepted"}"#.to_vec()),
                "application/json",
                person && change,
            ),
            (
                "checkpoint create",
                "POST /v1/files/f/checkpoints".into(),
                Some(
                    format!(
                        r#"{{"key":"k-{}","kind":"manual","label":"again"}}"#,
                        who.actor
                    )
                    .into_bytes(),
                ),
                "application/json",
                create,
            ),
            (
                "checkpoint state",
                format!("GET /v1/files/f/checkpoints/{n}/state"),
                None,
                "application/json",
                person && read,
            ),
        ];
        for (name, line, body, ct, allowed) in cases {
            let (method, path) = line.split_once(' ').unwrap();
            let (status, v) = rest_raw(&h, who, method, path, body, ct).await;
            let code = code_of(&v);
            let ok = if allowed {
                status == 200
            } else {
                (status, code) == (403, "forbidden")
            };
            if !ok {
                failures.push(format!(
                    "{} on {name}: allowed {allowed}, got {status} {v}",
                    who.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The lists keep the rule they had: a signed-in caller of the workspace reads them whatever its cap. What they say
/// about what the caller may do (`canReview`, `canCreate`) is the rule the refusal uses, so the two cannot drift.
#[tokio::test]
async fn the_lists_stay_open_and_say_what_the_caller_may_do_by_the_rule_that_refuses() {
    let h = world().await;
    seed(&h).await;
    for who in EVERYONE {
        let change = who.holds(RiskTier::Change);
        let (s, list) = rest(&h, who, "GET", "/v1/files/f/batches", None).await;
        assert_eq!(s, 200, "{} {list}", who.name);
        let person = who.is_person();
        assert_eq!(
            list["canReview"],
            person && change,
            "{} canReview {list}",
            who.name
        );
        let (s, list) = rest(&h, who, "GET", "/v1/files/f/checkpoints", None).await;
        assert_eq!(s, 200, "{} {list}", who.name);
        let create = person && change && who.holds(RiskTier::Read);
        assert_eq!(list["canCreate"], create, "{} canCreate {list}", who.name);
    }
}

/// A registry policy that cannot be read fails closed for everyone, a person and an agent with every tier included.
#[tokio::test]
async fn a_policy_that_cannot_be_read_refuses_everyone() {
    let h = world_with(Wiring {
        upload_tool: "not_a_registered_tool",
        ..Wiring::default()
    })
    .await;
    for who in EVERYONE {
        let (s, v) = rest_raw(
            &h,
            who,
            "POST",
            "/v1/assets",
            Some(png()),
            "application/octet-stream",
        )
        .await;
        assert_eq!((s, code_of(&v)), (403, "forbidden"), "{}: {v}", who.name);
        let c = connect(&h, who.token).await;
        let r = call(&c, "upload_asset", json!({"data": b64(&png())})).await;
        assert!(r.is_error, "{}: {}", who.name, r.body);
        assert_eq!(code_of(&r.body), "forbidden", "{}: {}", who.name, r.body);
    }
    // The route the policy does not name still works.
    let (s, _) = rest(&h, &BEA, "GET", "/v1/files/f/checkpoints", None).await;
    assert_eq!(s, 200);
}

/// The caller cannot widen its own cap: the cap and the kind come from the credential, so nothing in a call, an actor
/// string or a header changes them.
#[tokio::test]
async fn nothing_a_caller_sends_widens_its_cap() {
    let h = world().await;
    seed(&h).await;
    let c = connect(&h, READER.token).await;
    let mut args = json!({"file": "f", "css": CSS, "idempotencyKey": "k", "actor": "user:bea", "tier": "change", "kind": "person"});
    let r = call(&c, "import_tokens", args.clone()).await;
    assert_eq!(code_of(&r.body), "forbidden", "{}", r.body);
    args["actor"] = json!("agent:all");
    let r = call(&c, "import_tokens", args).await;
    assert_eq!(code_of(&r.body), "forbidden", "{}", r.body);
    let (s, v) = rest_raw(
        &h,
        &READER,
        "POST",
        "/v1/assets",
        Some(png()),
        "application/octet-stream",
    )
    .await;
    assert_eq!((s, code_of(&v)), (403, "forbidden"), "{v}");
}

/// The check a route is handed: `check_of` reads the registry's policy through the principal of the caller, so a
/// policy that cannot be read is `Deny` for a person and for an agent, a `Deny` stays `Deny`, a person's `Ask` is
/// `Auto`, an agent's `Ask` stays `Ask`, and a tier outside the cap is `Deny` whatever the registry says.
#[test]
fn a_check_reads_the_registry_policy_through_the_principal() {
    use meldframe_module::Policy;
    use meldframe_principal::{Principal, Tiers};
    let person = Principal::person("ws_1", "user:bea");
    let all = Principal::agent("ws_1", "agent:all", Tiers::all());
    let reader = Principal::agent("ws_1", "agent:reader", Tiers::of(&[RiskTier::Read]));
    let table = |tier, registry: Option<Policy>| {
        let check = meldframe_http::check_of(tier, registry);
        (check(&person), check(&all), check(&reader))
    };
    let (a, d, k) = (Policy::Auto, Policy::Deny, Policy::Ask);
    assert_eq!(table(RiskTier::Delete, None), (d, d, d));
    assert_eq!(table(RiskTier::Delete, Some(k)), (a, k, d));
    assert_eq!(table(RiskTier::Delete, Some(d)), (d, d, d));
    assert_eq!(table(RiskTier::Change, Some(a)), (a, a, d));
    assert_eq!(table(RiskTier::Read, Some(a)), (a, a, a));
    // `standard` is the registry's default policy of the tier, read the same way.
    assert_eq!(meldframe_http::standard(RiskTier::Change)(&reader), d);
    assert_eq!(meldframe_http::standard(RiskTier::Delete)(&all), k);
    assert_eq!(meldframe_http::standard(RiskTier::Delete)(&person), a);
}
