//! The purge is the one rule of the adapter written in SQL as well as in Rust. Here it is held to the Rust rule at every
//! instant around each limit: a session row survives a purge exactly when `Session::is_live` says it is alive, and the
//! lookup of the same row agrees; a login attempt survives exactly when `attempt_live` says so.

mod pg_common;

use std::collections::BTreeSet;

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    EndReason, Ended, IdentityStore, PersonId, Session, WorkspaceId, attempt_live,
};
use pg_common::build::*;
use pg_common::{Sql, fresh};

fn limits_small() -> SessionLimits {
    SessionLimits {
        idle_ms: 1_000,
        absolute_ms: 10_000,
    }
}

struct Row {
    n: u32,
    created: u64,
    last_seen: u64,
    ended: Option<u64>,
}

fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    let mut n = 0;
    for created in [100u64, 4_000, 20_000] {
        for d in [0u64, 1, 999, 1_000, 1_001, 9_999, 10_000, 70_000] {
            for ended in [None, Some(created)] {
                n += 1;
                rows.push(Row {
                    n,
                    created,
                    last_seen: created + d,
                    ended,
                });
            }
        }
    }
    rows
}

fn as_session(row: &Row, person: &PersonId, workspace: &WorkspaceId) -> Session {
    Session {
        name: session_name(row.n),
        person: person.clone(),
        workspace: workspace.clone(),
        idp_sid: None,
        created_ms: row.created,
        last_seen_ms: row.last_seen,
        ended: row.ended.map(|at_ms| Ended {
            at_ms,
            reason: EndReason::SignedOut,
        }),
    }
}

fn insert(sql: &mut Sql, row: &Row, person: &PersonId, workspace: &WorkspaceId) {
    let (ended_at, reason) = match row.ended {
        Some(at) => (at.to_string(), "'signed_out'"),
        None => ("null".to_owned(), "null"),
    };
    sql.exec(&format!(
        "insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms, ended_at_ms, end_reason) \
         values ('{}', '{}', '{}', {}, {}, {ended_at}, {reason})",
        session_name(row.n).as_str(),
        person.as_str(),
        workspace.as_str(),
        row.created,
        row.last_seen
    ))
    .unwrap();
}

#[test]
fn a_session_row_survives_the_purge_exactly_when_it_is_alive() {
    let Some(mut s) = fresh() else {
        return eprintln!("SKIPPED purge: the identity backend is not available");
    };
    let who = person(&mut s, 1);
    let (p, w) = (who.person.id.clone(), who.workspace.clone());
    let mut sql = s.sql();
    let limits = limits_small();
    let nows = [
        0u64, 99, 100, 101, 1_099, 1_100, 3_999, 4_000, 4_999, 5_000, 5_001, 10_099, 10_100,
        14_000, 14_001, 19_939, 19_940, 19_999, 20_000, 20_999, 21_000, 30_000, 30_100, 60_099,
        60_100, 90_000, 90_100,
    ];
    let mut checked = 0;
    for now in nows {
        sql.exec("delete from sign_in_sessions").unwrap();
        for row in rows() {
            insert(&mut sql, &row, &p, &w);
        }
        let mut expected = BTreeSet::new();
        for row in rows() {
            let session = as_session(&row, &p, &w);
            let alive = session.is_live(now, &limits);
            // The lookup is the Rust rule over the stored row, so it must agree before the purge.
            let found = s
                .find_session(&session.name, now, &limits)
                .unwrap()
                .is_some();
            assert_eq!(
                found, alive,
                "find: now {now} created {} last_seen {} ended {:?}",
                row.created, row.last_seen, row.ended
            );
            if alive {
                expected.insert(row.n);
            }
            checked += 1;
        }
        let purged = s.purge(now, &limits).unwrap();
        let total = rows().len();
        assert_eq!(purged.sessions, total - expected.len(), "now {now}");
        let left: BTreeSet<u32> = rows()
            .iter()
            .filter(|r| {
                sql.number(&format!(
                    "select count(*) from sign_in_sessions where id_hash = '{}'",
                    session_name(r.n).as_str()
                )) == 1
            })
            .map(|r| r.n)
            .collect();
        assert_eq!(
            left, expected,
            "now {now}: the rows left are the rows alive"
        );
    }
    assert_eq!(checked, nows.len() * rows().len());
}

#[test]
fn an_attempt_row_survives_the_purge_exactly_when_it_is_live() {
    let Some(mut s) = fresh() else {
        return eprintln!("SKIPPED purge: the identity backend is not available");
    };
    let mut sql = s.sql();
    let nows = [
        0u64,
        1,
        59_999,
        60_000,
        60_001,
        600_000,
        600_001,
        T0,
        T0 + 1,
        T0 + 599_999,
        T0 + 600_000,
        T0 + 600_001,
    ];
    for now in nows {
        sql.exec("delete from login_attempts").unwrap();
        let ages: [i128; 10] = [
            -60_001, -60_000, -1, 0, 1, 599_999, 600_000, 600_001, 5_000_000, 1,
        ];
        let mut made = Vec::new();
        for (i, age) in ages.into_iter().enumerate() {
            let created = i128::from(now) - age;
            if !(0..=i128::from(i64::MAX)).contains(&created) {
                continue;
            }
            let created = created as u64;
            let name = attempt_name(i as u32);
            sql.exec(&format!(
                "insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms) values ('{}', '{a}', '{a}', '{a}', '/', {created})",
                name.as_str(),
                a = "a".repeat(43)
            ))
            .unwrap();
            made.push((name, created));
        }
        let live = made.iter().filter(|(_, c)| attempt_live(now, *c)).count();
        let purged = s.purge(now, &limits()).unwrap();
        assert_eq!(purged.attempts, made.len() - live, "now {now}");
        for (name, created) in &made {
            let there = sql.number(&format!(
                "select count(*) from login_attempts where name_hash = '{}'",
                name.as_str()
            )) == 1;
            assert_eq!(
                there,
                attempt_live(now, *created),
                "now {now} created {created}"
            );
        }
    }
}

#[test]
fn the_purge_removes_no_person_workspace_or_grant() {
    let Some(mut s) = fresh() else {
        return eprintln!("SKIPPED purge: the identity backend is not available");
    };
    let who = person(&mut s, 1);
    s.admit_token(&claim(&who, "https://agent.example/c", T0), &ticket(1), T0)
        .unwrap();
    s.start_session(new_session(&who, 1), T0, &limits())
        .unwrap();
    let purged = s.purge(T0 + 400 * DAY, &limits()).unwrap();
    assert_eq!((purged.sessions, purged.attempts), (1, 0));
    let mut sql = s.sql();
    assert_eq!(sql.number("select count(*) from people"), 1);
    assert_eq!(sql.number("select count(*) from workspaces"), 1);
    assert_eq!(sql.number("select count(*) from agent_grants"), 1);
}
