//! What the database keeps across a restart: a second connection, with a pool of its own, reads what the first wrote,
//! and the migration that made the tables ran from an empty schema and runs again as a no-op.

mod pg_common;

use meldframe_identity::{
    Admission, GrantState, IdentityStore, IdpRevoke, RevokeAnswer, SignIn, TierCap,
};
use meldframe_identity_pg::{EventKind, NewEvent};
use pg_common::build::*;
use pg_common::fresh;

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

#[test]
fn the_migration_from_empty_made_every_identity_table() {
    scratch!(s);
    let mut sql = s.sql();
    let tables = sql
        .text(
            "select string_agg(table_name, ',' order by table_name) from information_schema.tables \
             where table_schema = current_schema() and table_type = 'BASE TABLE' \
             and table_name in ('people', 'workspaces', 'memberships', 'allowed_subjects', 'sign_in_sessions', \
                                'login_attempts', 'backchannel_jti', 'agent_grants', 'auth_events')",
        )
        .unwrap();
    assert_eq!(
        tables,
        "agent_grants,allowed_subjects,auth_events,backchannel_jti,login_attempts,memberships,people,sign_in_sessions,workspaces"
    );
    assert!(
        sql.number("select max(version) from _sqlx_migrations where success") >= 9,
        "the identity migration is the ninth, and a later one may follow it"
    );
    assert_eq!(
        sql.text("select description from _sqlx_migrations where version = 9")
            .as_deref(),
        Some("identity")
    );
    // A second connection finds the schema managed and applies nothing.
    let again = s.reconnect();
    assert_eq!(again.is_allowed(&subject("nobody")), Ok(false));
    assert_eq!(
        sql.number("select count(*) from _sqlx_migrations where version = 9"),
        1
    );
}

#[test]
fn everything_written_is_read_by_a_second_connection() {
    scratch!(s);
    let who = person(&mut s, 1);
    s.allow_subject(&subject("listed")).unwrap();
    s.start_session(new_session(&who, 1), T0, &limits())
        .unwrap();
    s.begin_login(&attempt_name(1), new_attempt(1), T0).unwrap();
    let Admission::Pending { grant, .. } = s
        .admit_token(&claim(&who, "https://agent.example/c", T0), &ticket(1), T0)
        .unwrap()
    else {
        panic!("pending")
    };
    s.approve_grant(
        &who.person.id,
        &grant.id,
        TierCap::of(&[
            meldframe_module::RiskTier::Read,
            meldframe_module::RiskTier::Change,
        ]),
        T0 + 1,
    )
    .unwrap();
    s.revoke_grant(&who.person.id, &grant.id, T0 + 2).unwrap();
    let event = NewEvent::new(EventKind::GrantRevoked, "revoked")
        .unwrap()
        .of_person(&who.person.id)
        .about_grant(&grant.id);
    s.record_event(&event, T0 + 2).unwrap();
    let before = s.grant(&grant.id).unwrap().unwrap();

    // The first handle goes on; a second store reads the same schema.
    let mut second = s.reconnect();
    assert_eq!(second.is_allowed(&subject("listed")), Ok(true));
    assert_eq!(
        second.person(&who.person.id).unwrap(),
        Some(who.person.clone())
    );
    assert_eq!(
        second.person_by_subject(&who.person.subject).unwrap(),
        Some(who.person.clone())
    );
    assert_eq!(second.memberships_of(&who.person.id).unwrap().len(), 1);
    assert!(
        second
            .find_session(&session_name(1), T0 + 1, &limits())
            .unwrap()
            .is_some()
    );
    assert_eq!(
        second
            .sessions_of(&who.person.id, T0 + 1, &limits())
            .unwrap()
            .len(),
        1
    );
    let after = second.grant(&grant.id).unwrap().unwrap();
    assert_eq!(after, before);
    assert_eq!(
        (
            after.state,
            after.idp_revoke,
            after.cap.to_stored().as_str()
        ),
        (GrantState::Revoked, IdpRevoke::Queued, "read,change")
    );
    assert_eq!(second.events_of(&who.person.id, 10).unwrap().len(), 1);
    // The queued call survives and can be answered by the second process, and the first sees the answer.
    let due = second.due_revokes(T0 + 2, 10).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(
        (due[0].grant.clone(), due[0].subject.clone()),
        (grant.id.clone(), who.person.subject.clone())
    );
    second
        .record_revoke(&grant.id, RevokeAnswer::Confirmed, T0 + 3)
        .unwrap();
    assert_eq!(
        s.grant(&grant.id).unwrap().unwrap().confirmed_ms,
        Some(T0 + 3)
    );
    // A login is read once across the two.
    assert!(second.take_login(&attempt_name(1)).unwrap().is_some());
    assert!(s.take_login(&attempt_name(1)).unwrap().is_none());
    // The sessions of the first are the second's to end.
    assert!(second.end_session(&session_name(1), T0 + 4).unwrap());
    assert!(
        s.find_session(&session_name(1), T0 + 5, &limits())
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_sign_in_after_the_restart_finds_the_person_and_makes_no_second_one() {
    scratch!(s);
    let first = person(&mut s, 1);
    let mut second = s.reconnect();
    let claim = SignIn::new(first.person.subject.clone(), "Ada", ids(9), OPEN);
    let again = second.sign_in(claim).unwrap();
    assert!(!again.created);
    assert_eq!(
        (again.person.id, again.workspace),
        (first.person.id, first.workspace)
    );
    assert_eq!(s.sql().number("select count(*) from people"), 1);
}
