//! ADR-0022, slice 15b: `whoami` says what kind of principal the credential is and which risk tiers it holds, so an
//! agent can tell before it calls a tool what the server will let it do. A real MCP client against the whole server
//! as `main.rs` wires it, with a person and agents of every cap.

mod mcp_common;
mod principal_world;

use mcp_common::{Called, call, connect};
use principal_world::{ALL, BEA, EDITOR, EVERYONE, NOBODY, READER, WRITER, Who, world};
use serde_json::{Value, json};

async fn whoami(h: &mcp_common::Harness, who: &Who) -> Called {
    let c = connect(h, who.token).await;
    call(&c, "whoami", json!({})).await
}

fn names(v: &Value) -> Vec<&str> {
    v.as_array()
        .unwrap_or_else(|| panic!("tiers is a list: {v}"))
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect()
}

/// The tiers a credential holds, from the table of the world, in the order `whoami` lists them.
fn held(who: &Who) -> Vec<&'static str> {
    ["read", "change", "delete"]
        .into_iter()
        .zip([
            meldframe_module::RiskTier::Read,
            meldframe_module::RiskTier::Change,
            meldframe_module::RiskTier::Delete,
        ])
        .filter(|(_, t)| who.holds(*t))
        .map(|(n, _)| n)
        .collect()
}

#[tokio::test]
async fn whoami_names_the_kind_and_the_tiers_of_each_credential() {
    let h = world().await;
    for who in EVERYONE {
        let r = whoami(&h, who).await;
        assert!(!r.is_error, "{}: {}", who.name, r.body);
        let kind = if who.cap.is_none() { "person" } else { "agent" };
        assert_eq!(r.body["kind"], kind, "{}", who.name);
        assert_eq!(names(&r.body["tiers"]), held(who), "{}", who.name);
        assert_eq!(r.body["actor"], who.actor, "{}", who.name);
        assert_eq!(r.body["workspace"], "ws_1", "{}", who.name);
    }
}

#[tokio::test]
async fn the_cap_of_an_agent_is_listed_exactly() {
    let h = world().await;
    let want: [(&Who, &[&str]); 6] = [
        (&BEA, &["read", "change", "delete"]),
        (&ALL, &["read", "change", "delete"]),
        (&EDITOR, &["read", "change"]),
        (&READER, &["read"]),
        (&WRITER, &["change"]),
        (&NOBODY, &[]),
    ];
    for (who, tiers) in want {
        let r = whoami(&h, who).await;
        assert_eq!(names(&r.body["tiers"]), tiers, "{}", who.name);
    }
}

/// Two callers at once each hear about themselves: nothing is shared between calls, and a connection that was opened
/// first does not colour the answer of one opened after it.
#[tokio::test]
async fn callers_at_the_same_time_each_hear_their_own_tiers() {
    let h = world().await;
    let (a, b, c, d) = tokio::join!(
        whoami(&h, &READER),
        whoami(&h, &ALL),
        whoami(&h, &BEA),
        whoami(&h, &NOBODY)
    );
    assert_eq!(names(&a.body["tiers"]), ["read"]);
    assert_eq!(names(&b.body["tiers"]), ["read", "change", "delete"]);
    assert_eq!(
        (c.body["kind"].as_str(), names(&c.body["tiers"])),
        (Some("person"), vec!["read", "change", "delete"])
    );
    assert!(names(&d.body["tiers"]).is_empty());
    // And the same client asked twice says the same.
    let client = connect(&h, READER.token).await;
    let first = call(&client, "whoami", json!({})).await.body;
    let second = call(&client, "whoami", json!({})).await.body;
    assert_eq!(first, second);
}

/// The old members stay, in the same place and with the same values: a client written before this slice reads the same
/// answer, plus two more members.
#[tokio::test]
async fn whoami_keeps_its_old_members_and_adds_two() {
    let h = world().await;
    let r = whoami(&h, &READER).await;
    let mut keys: Vec<&str> = r
        .body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "actor",
            "batchLimit",
            "clientKind",
            "kind",
            "limits",
            "maxIdempotencyKeyLength",
            "ok",
            "rate",
            "tiers",
            "workspace"
        ]
    );
    assert_eq!(r.body["clientKind"], "agent");
    assert_eq!(r.body["batchLimit"], 100);
}

/// What `whoami` says is what the gate does: a tier it does not list is refused by the call that needs it, and a tier it
/// lists is not. The words of `whoami` are not a second table.
#[tokio::test]
async fn what_whoami_lists_is_what_a_call_of_that_tier_gets() {
    let h = world().await;
    for (n, who) in [&READER, &WRITER, &ALL, &NOBODY].into_iter().enumerate() {
        let id = format!("n{n}");
        let r = whoami(&h, who).await;
        let tiers = names(&r.body["tiers"]);
        let c = connect(&h, who.token).await;
        let read = call(&c, "get_tree", json!({"file": "f1"})).await;
        assert_eq!(
            !read.is_error,
            tiers.contains(&"read"),
            "{} read: {}",
            who.name,
            read.body
        );
        let write = call(
            &c,
            "apply_commands",
            json!({"file": "f1", "idempotencyKey": format!("k-{}", who.actor), "commands": [mcp_common::frame(&id, "A")]}),
        )
        .await;
        assert_eq!(
            !write.is_error,
            tiers.contains(&"change"),
            "{} change: {}",
            who.name,
            write.body
        );
    }
}
