//! E2.4: the call log in Postgres. Every entry the server logs is a row, a new process reads the newest entries
//! back, a workspace reads only its own, and a row holds no content.

#[path = "rooms_common/mod.rs"]
mod common;

use meldframe_host::calls::{CallEntry, CallLog, Decision};
use meldframe_module::RiskTier;
use meldframe_server::PgCallLog;

fn entry(ws: &str, tool: &str, outcome: &str) -> CallEntry {
    CallEntry {
        at: 1_000,
        workspace: ws.into(),
        actor: "agent:x".into(),
        grant_id: None,
        tool: tool.into(),
        file: "f1".into(),
        risk: Some(RiskTier::Change),
        decision: Some(Decision::Allow),
        outcome: outcome.into(),
    }
}

#[test]
fn logged_calls_are_rows_that_a_new_process_reads_back_per_workspace() {
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let mut log = PgCallLog::new(db.store());
    log.record(entry("ws_a", "apply_commands", "ok"));
    log.record(entry("ws_b", "get_tree", "ok"));
    let refused = CallEntry {
        risk: Some(RiskTier::Delete),
        decision: Some(Decision::Deny),
        ..entry("ws_a", "apply_commands", "forbidden")
    };
    log.record(refused.clone());
    log.record(CallEntry {
        risk: None,
        decision: None,
        ..entry("ws_a", "apply_commands", "invalid")
    });
    // The rows are written off the caller's thread: wait until they are there.
    log.flush();
    assert_eq!((log.dropped(), log.failed()), (0, 0));
    assert_eq!(log.recent(2).len(), 2, "recent reads the newest in memory");
    // A new process on the same database.
    let again = PgCallLog::new(db.reconnect());
    let a = again.of_workspace("ws_a", 10).unwrap();
    assert_eq!(
        a.iter().map(|e| e.outcome.as_str()).collect::<Vec<_>>(),
        ["ok", "forbidden", "invalid"],
        "oldest first, only ws_a"
    );
    assert_eq!(a[1], refused);
    assert_eq!(a[2].decision, None);
    assert_eq!(again.of_workspace("ws_b", 10).unwrap().len(), 1);
    assert!(again.of_workspace("ws_none", 10).unwrap().is_empty());
    assert_eq!(
        again.of_workspace("ws_a", 2).unwrap().len(),
        2,
        "the newest two"
    );
}

#[test]
fn a_server_on_postgres_keeps_its_calls_in_the_table() {
    use meldframe_host::{Op, Principal};
    use meldframe_server::{Backing, Server};
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let mut s = Server::assemble_in(Vec::new(), Backing::Postgres(db.reconnect()));
    let node =
        serde_json::from_value(serde_json::json!({"id": "n1", "type": "frame", "name": "SECRET"}))
            .unwrap();
    // An unknown tool is refused and logged; nothing reaches the room.
    let _ = s.submit_tool(
        "nope",
        "f1",
        &Principal::new("ws_a", "agent:x"),
        vec![Op::new(
            "k1",
            meldframe_protocol::Command::AddNode { node, index: None },
        )],
    );
    drop(s);
    let log = PgCallLog::new(db.reconnect());
    let mut rows = Vec::new();
    for _ in 0..200 {
        rows = log.of_workspace("ws_a", 10).unwrap();
        if !rows.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (rows[0].tool.as_str(), rows[0].file.as_str()),
        ("nope", "f1")
    );
    assert!(!format!("{rows:?}").contains("SECRET"), "no content");
}

/// A grant id of the shape the identity store makes (`agent_grants.id` of migration 0009).
const GRANT: &str = "gr_abcdefghijklmnopqrst";

#[test]
fn an_agents_call_is_a_row_with_its_grant_and_a_persons_has_none() {
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let mut log = PgCallLog::new(db.store());
    let agents = CallEntry {
        actor: format!("agent:{GRANT}"),
        grant_id: Some(GRANT.into()),
        ..entry("ws_a", "apply_commands", "ok")
    };
    log.record(agents.clone());
    // A refused call of the same agent is a row with the grant too, as its code says.
    let refused = CallEntry {
        outcome: "forbidden".into(),
        risk: Some(RiskTier::Delete),
        decision: Some(Decision::Deny),
        ..agents.clone()
    };
    log.record(refused.clone());
    log.record(CallEntry {
        actor: "person:per_abcdefghijklmnopqrst".into(),
        ..entry("ws_a", "apply_commands", "ok")
    });
    log.flush();
    assert_eq!((log.dropped(), log.failed()), (0, 0));
    let again = PgCallLog::new(db.reconnect());
    let rows = again.of_workspace("ws_a", 10).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], agents);
    assert_eq!(rows[1], refused);
    assert_eq!(rows[2].grant_id, None, "a person's call has none");
    // The column is what the join of a grant to its calls reads.
    let store = db.store();
    let by_grant: i64 = store.block_on(async {
        sqlx::query_scalar("select count(*) from calls where grant_id = $1")
            .bind(GRANT)
            .fetch_one(store.pool())
            .await
            .unwrap()
    });
    assert_eq!(by_grant, 2);
}

#[test]
fn rows_from_before_the_column_stay_valid_and_the_column_keeps_its_shape() {
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let store = db.store();
    let pool = store.pool();
    // A row as the log wrote it before slice 16a2: no `grant_id` in the statement.
    store.block_on(async {
        sqlx::query(
            "insert into calls (at_ms, workspace_id, actor, tool, file, risk, decision, outcome) \
             values (1, 'ws_a', 'agent:old', 'get_tree', 'f1', 'read', 'allow', 'ok')",
        )
        .execute(pool)
        .await
        .unwrap();
    });
    let log = PgCallLog::new(db.reconnect());
    let rows = log.of_workspace("ws_a", 10).unwrap();
    assert_eq!((rows.len(), rows[0].grant_id.as_deref()), (1, None));
    // The column takes an id of the shape of a grant's and nothing else, and a row never changes.
    for bad in [
        "gr_x",
        "GR_abcdefghijklmnopqrst",
        "gr_abcdefghijklmnopqrs1",
        "agent:gr_abcdefghijklmnopqrst",
        "",
    ] {
        let refused = store.block_on(async {
            sqlx::query(
                "insert into calls (at_ms, workspace_id, actor, tool, file, outcome, grant_id) \
                 values (1, 'ws_a', 'a', 't', 'f', 'ok', $1)",
            )
            .bind(bad)
            .execute(pool)
            .await
        });
        assert!(refused.is_err(), "{bad:?} was accepted");
    }
    let updated = store.block_on(async {
        sqlx::query("update calls set grant_id = $1")
            .bind(GRANT)
            .execute(pool)
            .await
    });
    assert!(
        updated.unwrap_err().to_string().contains("append-only"),
        "a call is never changed, the grant id included"
    );
}

#[test]
fn a_server_on_postgres_logs_the_grant_of_an_agent_and_none_for_a_person() {
    use meldframe_host::{Op, Principal};
    use meldframe_server::{Backing, Server};
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let mut s = Server::assemble_in(Vec::new(), Backing::Postgres(db.reconnect()));
    let op = || {
        let node =
            serde_json::from_value(serde_json::json!({"id": "n1", "type": "frame", "name": "x"}))
                .unwrap();
        vec![Op::new(
            "k1",
            meldframe_protocol::Command::AddNode { node, index: None },
        )]
    };
    for who in [
        Principal::new("ws_a", format!("agent:{GRANT}")),
        Principal::person("ws_a", "person:per_abcdefghijklmnopqrst"),
        Principal::new("ws_a", "agent:dev"),
    ] {
        // An unknown tool is refused and logged; nothing reaches the room.
        let _ = s.submit_tool("nope", "f1", &who, op());
    }
    drop(s);
    let log = PgCallLog::new(db.reconnect());
    let mut rows = Vec::new();
    for _ in 0..200 {
        rows = log.of_workspace("ws_a", 10).unwrap();
        if rows.len() == 3 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let grants: Vec<_> = rows.iter().map(|r| r.grant_id.as_deref()).collect();
    assert_eq!(grants, [Some(GRANT), None, None], "{rows:?}");
}
