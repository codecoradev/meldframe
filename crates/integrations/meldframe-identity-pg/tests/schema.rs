//! The schema of `0009_identity.sql`, asked with statements the adapter never makes: the words its checks accept are
//! exactly the words of the Rust enums, and a hand-written statement cannot store what a rule of a grant forbids (a
//! second live grant for a pair, a grant that is un-revoked, a lowered bound). The sessions, the people, the logins and
//! the cascade are `schema_rows.rs`. `tools/check-migrations.sh` asks the same from `psql` on a scratch database.

mod pg_common;

use std::collections::BTreeSet;

use meldframe_identity::{
    EndReason, GrantState, IdentityStore, IdpRevoke, RevokeReason, SignedIn, TierCap,
};
use meldframe_identity_pg::EventKind;
use meldframe_module::RiskTier;
use pg_common::build::*;
use pg_common::{Sql, fresh, refused, setup};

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

/// The words a check constraint on `table.column` lists, read from the catalogue.
fn words_of(sql: &mut Sql, table: &str, column: &str) -> BTreeSet<String> {
    let def = sql
        .text(&format!(
            "select pg_get_constraintdef(oid) from pg_constraint \
             where conrelid = '{table}'::regclass and contype = 'c' and pg_get_constraintdef(oid) like '%{column} = ANY%'"
        ))
        .unwrap_or_else(|| panic!("no word check on {table}.{column}"));
    def.split('\'')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

fn set_of<'a>(words: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    words.into_iter().map(str::to_owned).collect()
}

#[test]
fn the_words_the_checks_accept_are_exactly_the_words_of_the_enums() {
    scratch!(s);
    let mut sql = s.sql();
    assert_eq!(
        words_of(&mut sql, "sign_in_sessions", "end_reason"),
        set_of(EndReason::ALL.map(|w| w.as_str()))
    );
    assert_eq!(
        words_of(&mut sql, "agent_grants", "state"),
        set_of(GrantState::ALL.map(|w| w.as_str()))
    );
    assert_eq!(
        words_of(&mut sql, "agent_grants", "revoke_reason"),
        set_of(RevokeReason::ALL.map(|w| w.as_str()))
    );
    assert_eq!(
        words_of(&mut sql, "agent_grants", "idp_revoke"),
        set_of(IdpRevoke::ALL.map(|w| w.as_str()))
    );
    assert_eq!(
        words_of(&mut sql, "auth_events", "kind"),
        set_of(EventKind::ALL.map(|w| w.as_str()))
    );
    // Every non-empty set of the three tiers, as `to_stored` writes it, and no other word.
    let mut caps = BTreeSet::new();
    for mask in 1u8..8 {
        let tiers: Vec<RiskTier> = RiskTier::ALL
            .into_iter()
            .filter(|t| mask >> (*t as u8) & 1 == 1)
            .collect();
        caps.insert(TierCap::of(&tiers).to_stored());
    }
    assert_eq!(words_of(&mut sql, "agent_grants", "cap"), caps);
    assert_eq!(caps.len(), 7);
    // And the one role there is (a check of one word is stored as an equality, so it is asked with an insert).
    assert!(sql.text("select pg_get_constraintdef(oid) from pg_constraint where conrelid = 'memberships'::regclass and contype = 'c'")
        .is_some_and(|d| d.contains("'owner'")));
    let who = person(&mut s, 1);
    let member = format!(
        "insert into memberships (workspace_id, person_id, role) values ('{}', '{}', 'member')",
        who.workspace.as_str(),
        who.person.id.as_str()
    );
    refused(&mut sql, &member, "memberships_role_check");
}

fn gid(n: u8) -> String {
    format!("gr_{}{}", "a".repeat(19), char::from(b'a' + n))
}

const C: &str = "https://agent.example/c";

fn insert_grant(
    who: &SignedIn,
    id: &str,
    client: &str,
    state: &str,
    extra_cols: &str,
    extra_vals: &str,
) -> String {
    format!(
        "insert into agent_grants (id, person_id, workspace_id, client_id, client_hash, label, state, cap, created_ms{extra_cols}) \
         values ('{id}', '{}', '{}', '{client}', encode(sha256(convert_to('{client}', 'UTF8')), 'hex'), 'L', '{state}', 'read', 1{extra_vals})",
        who.person.id.as_str(),
        who.workspace.as_str()
    )
}

#[test]
fn a_second_live_grant_for_one_person_and_client_is_refused_whatever_wrote_it() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    sql.exec(&insert_grant(&who, &gid(1), C, "pending", "", ""))
        .unwrap();
    refused(
        &mut sql,
        &insert_grant(&who, &gid(2), C, "pending", "", ""),
        "agent_grants_one_live",
    );
    refused(
        &mut sql,
        &insert_grant(&who, &gid(2), C, "active", "", ""),
        "agent_grants_one_live",
    );
    // Another client, and the same client once the first is revoked, are fine.
    sql.exec(&insert_grant(
        &who,
        &gid(3),
        "https://agent.example/other",
        "pending",
        "",
        "",
    ))
    .unwrap();
    sql.exec(&format!(
        "update agent_grants set state = 'revoked', revoked_ms = 5, revoke_reason = 'denied' where id = '{}'",
        gid(1)
    ))
    .unwrap();
    sql.exec(&insert_grant(&who, &gid(2), C, "pending", "", ""))
        .unwrap();
    refused(
        &mut sql,
        &insert_grant(&who, &gid(4), C, "active", "", ""),
        "agent_grants_one_live",
    );
}

#[test]
fn the_client_key_of_a_grant_is_the_sha256_of_its_client_id() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    let bad = insert_grant(&who, &gid(1), C, "pending", "", "").replace(
        "encode(sha256(convert_to('https://agent.example/c', 'UTF8')), 'hex')",
        &format!("'{}'", "0".repeat(64)),
    );
    refused(&mut sql, &bad, "the client key of a grant");
    // The key the adapter writes is the one the core computes.
    s.admit_token(&claim(&who, C, T0), &ticket(1), T0).unwrap();
    let stored = sql.text("select client_hash from agent_grants").unwrap();
    assert_eq!(stored, client(C).hash().as_str());
}

#[test]
fn a_grant_is_made_pending_or_active_and_its_history_only_moves_forward() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    refused(
        &mut sql,
        &insert_grant(
            &who,
            &gid(1),
            C,
            "revoked",
            ", revoked_ms, revoke_reason",
            ", 2, 'denied'",
        ),
        "a grant is made pending or active",
    );
    refused(
        &mut sql,
        &insert_grant(&who, &gid(1), C, "pending", ", attempts", ", 1"),
        "a grant is made pending or active",
    );
    sql.exec(&insert_grant(
        &who,
        &gid(1),
        C,
        "active",
        ", not_before_ms, last_used_ms",
        ", 100, 50",
    ))
    .unwrap();
    let id = gid(1);
    // An active grant is never pending again; the bound and the last use only rise; what it was made with stays.
    refused(
        &mut sql,
        &format!("update agent_grants set state = 'pending' where id = '{id}'"),
        "never pending again",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set not_before_ms = 99 where id = '{id}'"),
        "only rises",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set not_before_ms = null where id = '{id}'"),
        "only rises",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set last_used_ms = 49 where id = '{id}'"),
        "only rises",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set label = 'other' where id = '{id}'"),
        "keeps what it was made with",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set created_ms = 2 where id = '{id}'"),
        "keeps what it was made with",
    );
    sql.exec(&format!(
        "update agent_grants set not_before_ms = 100, last_used_ms = 60 where id = '{id}'"
    ))
    .unwrap();
    // Revoked means a time and a reason, and both are written once.
    refused(
        &mut sql,
        &format!("update agent_grants set state = 'revoked' where id = '{id}'"),
        "agent_grants_check",
    );
    sql.exec(&format!(
        "update agent_grants set state = 'revoked', revoked_ms = 70, revoke_reason = 'revoked', \
         idp_revoke = 'queued', next_attempt_ms = 70 where id = '{id}'"
    ))
    .unwrap();
    refused(
        &mut sql,
        &format!("update agent_grants set state = 'active' where id = '{id}'"),
        "never changes its state",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set state = 'pending' where id = '{id}'"),
        "never changes its state",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set revoked_ms = 71 where id = '{id}'"),
        "never changes its state",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set revoke_reason = 'denied' where id = '{id}'"),
        "never changes its state",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set cap = 'read,change' where id = '{id}'"),
        "never changes its state",
    );
}

#[test]
fn a_call_to_the_provider_has_its_time_and_a_confirmation_is_final() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    let id = gid(1);
    sql.exec(&insert_grant(&who, &id, C, "active", "", ""))
        .unwrap();
    // A call that waits has its time and only it has one, and only a revoked grant owes a call.
    refused(
        &mut sql,
        &format!(
            "update agent_grants set idp_revoke = 'queued', next_attempt_ms = 1 where id = '{id}'"
        ),
        "agent_grants_check",
    );
    sql.exec(&format!(
        "update agent_grants set state = 'revoked', revoked_ms = 70, revoke_reason = 'revoked', idp_revoke = 'queued', next_attempt_ms = 70 where id = '{id}'"
    ))
    .unwrap();
    refused(
        &mut sql,
        &format!("update agent_grants set next_attempt_ms = null where id = '{id}'"),
        "agent_grants_check",
    );
    refused(
        &mut sql,
        &format!(
            "update agent_grants set idp_revoke = 'confirmed', next_attempt_ms = null where id = '{id}'"
        ),
        "agent_grants_check",
    );
    // A confirmation never precedes the revoke it confirms.
    refused(
        &mut sql,
        &format!(
            "update agent_grants set idp_revoke = 'confirmed', next_attempt_ms = null, confirmed_ms = 69 where id = '{id}'"
        ),
        "agent_grants_check",
    );
    sql.exec(&format!(
        "update agent_grants set idp_revoke = 'confirmed', next_attempt_ms = null, confirmed_ms = 70 where id = '{id}'"
    ))
    .unwrap();
    refused(
        &mut sql,
        &format!("update agent_grants set idp_revoke = 'cancelled' where id = '{id}'"),
        "a confirmed revoke is final",
    );
    refused(
        &mut sql,
        &format!("update agent_grants set confirmed_ms = 90 where id = '{id}'"),
        "a confirmed revoke is final",
    );
}

#[test]
fn grant_text_outside_the_shape_is_refused() {
    scratch!(s);
    let (who, mut sql) = setup(&mut s);
    refused(
        &mut sql,
        &insert_grant(&who, "gr_short", C, "pending", "", ""),
        "agent_grants_id_check",
    );
    refused(
        &mut sql,
        &insert_grant(
            &who,
            &gid(1),
            "https://agent.example/a b",
            "pending",
            "",
            "",
        ),
        "agent_grants_client_id_check",
    );
    refused(
        &mut sql,
        &insert_grant(&who, &gid(1), &"x".repeat(2_049), "pending", "", ""),
        "agent_grants_client_id_check",
    );
    refused(
        &mut sql,
        &insert_grant(&who, &gid(1), C, "pending", "", "").replace("'read'", "'read,read'"),
        "agent_grants_cap_check",
    );
    refused(
        &mut sql,
        &insert_grant(&who, &gid(1), C, "pending", "", "").replace("'L'", "''"),
        "agent_grants_label_check",
    );
    refused(
        &mut sql,
        &insert_grant(&who, &gid(1), C, "pending", "", "")
            .replace("'L'", &format!("'{}'", "l".repeat(129))),
        "agent_grants_label_check",
    );
    refused(
        &mut sql,
        &insert_grant(&who, &gid(1), C, "pending", "", "").replace(", 1)", ", -1)"),
        "agent_grants_created_ms_check",
    );
    // 128 characters of label and 2,048 bytes of client id are the most there is, and fit.
    sql.exec(
        &insert_grant(
            &who,
            &gid(1),
            &format!("https://{}", "c".repeat(2_040)),
            "pending",
            "",
            "",
        )
        .replace("'L'", &format!("'{}'", "l".repeat(128))),
    )
    .unwrap();
}
