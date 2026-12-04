//! The rest of the schema of `0009_identity.sql`, asked with statements the adapter never makes: a session keeps its
//! shape and never comes back, a person keeps their id and the first time they were disabled, a login attempt outside
//! the shape is refused, and a delete cascades from the person and the workspace down. The grants are `schema.rs`.
//! `tools/check-migrations.sh` asks the same from `psql` on a scratch database.

mod pg_common;

use meldframe_identity::{IdentityStore, SignedIn};
use pg_common::build::*;
use pg_common::{Sql, fresh, refused, setup};

const C: &str = "https://agent.example/c";

macro_rules! scratch {
    ($name:ident) => {
        let Some(mut $name) = fresh() else {
            eprintln!(
                "SKIPPED {}: the identity backend is not available",
                module_path!()
            );
            return;
        };
        let _ = &mut $name;
    };
}

/// A session row of `who` made by hand.
fn insert_session(who: &SignedIn, hash: &str, created: u64, last_seen: u64) -> String {
    format!(
        "insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms) values ('{hash}', '{}', '{}', {created}, {last_seen})",
        who.person.id.as_str(),
        who.workspace.as_str()
    )
}

fn hash(n: u32) -> String {
    session_name(n).as_str().to_owned()
}

#[test]
fn a_session_keeps_its_shape_and_never_comes_back() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    let other = person(&mut s, 2);
    refused(
        &mut sql,
        &insert_session(&who, "not-a-digest", 10, 10),
        "sign_in_sessions_id_hash_check",
    );
    refused(
        &mut sql,
        &insert_session(&who, &hash(1), 10, 9),
        "sign_in_sessions_check",
    );
    // The workspace of a session is one its person belongs to: the other person's is not.
    let foreign = insert_session(&who, &hash(1), 10, 10)
        .replace(who.workspace.as_str(), other.workspace.as_str());
    refused(
        &mut sql,
        &foreign,
        "sign_in_sessions_workspace_id_person_id_fkey",
    );
    refused(
        &mut sql,
        &insert_session(&who, &hash(1), 10, 10)
            .replace("last_seen_ms)", "last_seen_ms, ended_at_ms)")
            .replace("10, 10)", "10, 10, 11)"),
        "sign_in_sessions_check",
    );
    sql.exec(&insert_session(&who, &hash(1), 10, 10)).unwrap();
    let id = hash(1);
    refused(
        &mut sql,
        &format!("update sign_in_sessions set created_ms = 9 where id_hash = '{id}'"),
        "keeps what it was made with",
    );
    refused(
        &mut sql,
        &format!("update sign_in_sessions set idp_sid = 'sid' where id_hash = '{id}'"),
        "keeps what it was made with",
    );
    sql.exec(&format!(
        "update sign_in_sessions set last_seen_ms = 30 where id_hash = '{id}'"
    ))
    .unwrap();
    refused(
        &mut sql,
        &format!("update sign_in_sessions set last_seen_ms = 29 where id_hash = '{id}'"),
        "only rises",
    );
    sql.exec(&format!("update sign_in_sessions set ended_at_ms = 40, end_reason = 'signed_out' where id_hash = '{id}'")).unwrap();
    // Ended, nothing about it moves: not the end, not the reason, not the last use.
    refused(
        &mut sql,
        &format!(
            "update sign_in_sessions set ended_at_ms = null, end_reason = null where id_hash = '{id}'"
        ),
        "never changes",
    );
    refused(
        &mut sql,
        &format!("update sign_in_sessions set ended_at_ms = 41 where id_hash = '{id}'"),
        "never changes",
    );
    refused(
        &mut sql,
        &format!("update sign_in_sessions set end_reason = 'evicted' where id_hash = '{id}'"),
        "never changes",
    );
    refused(
        &mut sql,
        &format!("update sign_in_sessions set last_seen_ms = 99 where id_hash = '{id}'"),
        "never changes",
    );
    // A person is never moved to another by an update.
    refused(
        &mut sql,
        &format!(
            "update sign_in_sessions set person_id = '{}' where id_hash = '{id}'",
            other.person.id.as_str()
        ),
        "keeps what it was made with",
    );
    assert_eq!(sql.number("select last_seen_ms from sign_in_sessions"), 30);
}

#[test]
fn a_person_keeps_their_id_and_the_first_time_they_were_disabled() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    let id = who.person.id.as_str();
    refused(
        &mut sql,
        &format!(
            "update people set id = 'per_{}' where id = '{id}'",
            "b".repeat(20)
        ),
        "keeps their id",
    );
    refused(
        &mut sql,
        &format!("update people set display_name = '' where id = '{id}'"),
        "people_display_name_check",
    );
    sql.exec(&format!(
        "update people set disabled_at_ms = 50 where id = '{id}'"
    ))
    .unwrap();
    refused(
        &mut sql,
        &format!("update people set disabled_at_ms = 51 where id = '{id}'"),
        "disabled once",
    );
    refused(
        &mut sql,
        &format!("update people set disabled_at_ms = null where id = '{id}'"),
        "disabled once",
    );
    // The same subject of the same issuer is one person; at another issuer it is another.
    let dup = format!(
        "insert into people (id, issuer, subject, display_name) values ('per_{}', '{ISSUER}', 'user1', 'Ada')",
        "c".repeat(20)
    );
    refused(&mut sql, &dup, "people_issuer_subject_key");
    sql.exec(&dup.replace(ISSUER, "https://other.example/"))
        .unwrap();
    refused(
        &mut sql,
        "insert into people (id, issuer, subject, display_name) values ('per_bad', 'i', 's', 'n')",
        "people_id_check",
    );
}

#[test]
fn a_login_attempt_outside_the_shape_is_refused() {
    scratch!(s);
    let mut sql = s.sql();
    let ok = format!("'{}'", "a".repeat(43));
    let row = |hash: &str, state: &str, ret: &str| {
        format!(
            "insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms) values ('{hash}', {state}, {ok}, {ok}, '{ret}', 1)"
        )
    };
    let hex = "a".repeat(64);
    refused(
        &mut sql,
        &row("nothex", &ok, "/"),
        "login_attempts_name_hash_check",
    );
    refused(
        &mut sql,
        &row(&hex, &format!("'{}'", "a".repeat(42)), "/"),
        "login_attempts_state_check",
    );
    refused(
        &mut sql,
        &row(&hex, &format!("'{}'", "a".repeat(129)), "/"),
        "login_attempts_state_check",
    );
    refused(
        &mut sql,
        &row(&hex, &format!("'{} '", "a".repeat(42)), "/"),
        "login_attempts_state_check",
    );
    refused(
        &mut sql,
        &row(&hex, &ok, "https://evil.example/"),
        "login_attempts_return_to_check",
    );
    refused(
        &mut sql,
        &row(&hex, &ok, ""),
        "login_attempts_return_to_check",
    );
    sql.exec(&row(&hex, &ok, "/files/f")).unwrap();
}

#[test]
fn a_delete_cascades_from_the_person_and_the_workspace_down() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    let other = person(&mut s, 2);
    s.start_session(new_session(&who, 1), T0, &limits())
        .unwrap();
    s.start_session(new_session(&other, 2), T0, &limits())
        .unwrap();
    s.admit_token(&claim(&who, C, T0), &ticket(1), T0).unwrap();
    s.admit_token(&claim(&other, C, T0), &ticket(2), T0)
        .unwrap();
    let count = |sql: &mut Sql, table: &str, col: &str, id: &str| {
        sql.number(&format!(
            "select count(*) from {table} where {col} = '{id}'"
        ))
    };
    let (p, w) = (who.person.id.as_str(), who.workspace.as_str());
    sql.exec(&format!("delete from memberships where person_id = '{p}'"))
        .unwrap();
    assert_eq!(
        count(&mut sql, "sign_in_sessions", "person_id", p),
        0,
        "the membership took the session with it"
    );
    assert_eq!(
        count(&mut sql, "agent_grants", "person_id", p),
        0,
        "and the grant"
    );
    assert_eq!(count(&mut sql, "people", "id", p), 1, "the person stays");
    sql.exec(&format!("delete from people where id = '{p}'"))
        .unwrap();
    assert_eq!(
        count(&mut sql, "workspaces", "id", w),
        0,
        "the person took the workspace they own"
    );
    // Nothing of the other person went.
    let o = other.person.id.as_str();
    assert_eq!(count(&mut sql, "sign_in_sessions", "person_id", o), 1);
    assert_eq!(count(&mut sql, "agent_grants", "person_id", o), 1);
    sql.exec(&format!(
        "delete from workspaces where id = '{}'",
        other.workspace.as_str()
    ))
    .unwrap();
    assert_eq!(count(&mut sql, "sign_in_sessions", "person_id", o), 0);
    assert_eq!(count(&mut sql, "agent_grants", "person_id", o), 0);
    assert_eq!(count(&mut sql, "memberships", "person_id", o), 0);
}
