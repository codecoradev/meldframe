//! The auth log, the `jti` set and the janitor: what is written, the two bounds on refused sign-ins, the erasure of a
//! subject, the 90 days of retention measured against hand-made rows, and the table's own refusal of every other edit.

mod pg_common;

use meldframe_auth::SessionLimits;
use meldframe_identity::IdentityStore;
use meldframe_identity_pg::{
    EVENT_RETENTION_MS, EventKind, MAX_REFUSED_PER_DAY, NewEvent, Recorded, day_of,
};
use pg_common::build::*;
use pg_common::{Sql, fresh};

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

fn db_now(sql: &mut Sql) -> u64 {
    u64::try_from(sql.number("select (extract(epoch from clock_timestamp()) * 1000)::bigint"))
        .unwrap()
}

#[test]
fn every_kind_is_written_with_its_ids_and_code_and_read_back() {
    scratch!(s);
    let who = person(&mut s, 1);
    let grant = ticket(1).id;
    for (n, kind) in EventKind::ALL.into_iter().enumerate() {
        if kind == EventKind::SignInRefused {
            continue;
        }
        let event = NewEvent::new(kind, "some_code_1")
            .unwrap()
            .of_person(&who.person.id)
            .in_workspace(&who.workspace)
            .about_grant(&grant);
        assert_eq!(
            s.record_event(&event, T0 + n as u64).unwrap(),
            Recorded::Written
        );
    }
    let read = s.events_of(&who.person.id, 100).unwrap();
    assert_eq!(read.len(), EventKind::ALL.len() - 1);
    for (event, kind) in read.iter().zip(
        EventKind::ALL
            .into_iter()
            .filter(|k| *k != EventKind::SignInRefused),
    ) {
        assert_eq!(event.kind, kind);
        assert_eq!(event.person.as_ref(), Some(&who.person.id));
        assert_eq!(event.workspace.as_ref(), Some(&who.workspace));
        assert_eq!(event.grant.as_ref(), Some(&grant));
        assert_eq!(
            (event.code.as_str(), event.subject.as_deref()),
            ("some_code_1", None)
        );
    }
    assert_eq!(
        s.events_of(&who.person.id, 3).unwrap().len(),
        3,
        "the limit is kept"
    );
    assert_eq!(read[0].at_ms, T0);
}

#[test]
fn a_code_is_a_word_of_ours_and_only_a_refused_sign_in_holds_a_subject() {
    for bad in [
        "",
        "Signup",
        "has space",
        "a-b",
        "x\0y",
        "caf\u{e9}",
        "\u{202e}",
        &"a".repeat(65),
    ] {
        assert!(NewEvent::new(EventKind::SignIn, bad).is_none(), "{bad:?}");
        assert!(NewEvent::refused(&subject("x"), bad).is_none(), "{bad:?}");
    }
    assert!(NewEvent::new(EventKind::SignIn, &"a".repeat(64)).is_some());
    assert!(NewEvent::new(EventKind::SignIn, "a_1").is_some());
    assert!(
        NewEvent::new(EventKind::SignInRefused, "signup_closed").is_none(),
        "refused has its own constructor"
    );
}

#[test]
fn a_refused_sign_in_holds_the_subject_and_no_issuer() {
    scratch!(s);
    let one = subject("opaque-sub-1");
    s.record_event(&NewEvent::refused(&one, "signup_closed").unwrap(), T0)
        .unwrap();
    let mut sql = s.sql();
    assert_eq!(
        sql.text("select subject from auth_events").as_deref(),
        Some("opaque-sub-1")
    );
    assert_eq!(
        sql.number("select count(*) from auth_events where row_to_json(auth_events)::text like '%id.example%'"),
        0,
        "the issuer is not in the row"
    );
    let listed = s.refused(10).unwrap();
    assert_eq!(
        (listed.len(), listed[0].subject.as_str(), listed[0].at_ms),
        (1, "opaque-sub-1", T0)
    );
}

#[test]
fn a_subject_is_one_row_for_each_utc_day() {
    scratch!(s);
    let a = NewEvent::refused(&subject("a"), "signup_closed").unwrap();
    let b = NewEvent::refused(&subject("b"), "signup_closed").unwrap();
    assert_eq!(s.record_event(&a, T0).unwrap(), Recorded::Written);
    assert_eq!(s.record_event(&a, T0 + 1).unwrap(), Recorded::AlreadyToday);
    assert_eq!(s.record_event(&b, T0 + 2).unwrap(), Recorded::Written);
    // The same instant on the next day is a new row; the last millisecond of the day is still the same day.
    let midnight = (day_of(T0) + 1) * 86_400_000;
    assert_eq!(
        s.record_event(&a, midnight - 1).unwrap(),
        Recorded::AlreadyToday
    );
    assert_eq!(s.record_event(&a, midnight).unwrap(), Recorded::Written);
    assert_eq!(s.sql().number("select count(*) from auth_events"), 3);
    let listed = s.refused(10).unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|r| r.subject.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"],
        "latest first"
    );
}

#[test]
fn the_day_cap_is_a_thousand_refused_sign_ins_and_other_events_are_not_counted() {
    scratch!(s);
    s.sql()
        .exec(&format!(
            "insert into auth_events (kind, code, subject, at_ms) select 'sign_in_refused', 'signup_closed', 'f' || i, {T0} from generate_series(1, {}) as i",
            MAX_REFUSED_PER_DAY
        ))
        .unwrap();
    let over = NewEvent::refused(&subject("one-too-many"), "signup_closed").unwrap();
    assert_eq!(s.record_event(&over, T0).unwrap(), Recorded::DayFull);
    // Other kinds are not bounded by it, and the next day has its own thousand.
    let other = NewEvent::new(EventKind::SignIn, "ok").unwrap();
    assert_eq!(s.record_event(&other, T0).unwrap(), Recorded::Written);
    assert_eq!(
        s.record_event(&over, T0 + 86_400_000).unwrap(),
        Recorded::Written
    );
    assert_eq!(
        s.sql()
            .number("select count(*) from auth_events where subject = 'one-too-many'"),
        1
    );
}

#[test]
fn erasing_a_subject_removes_it_and_changes_nothing_else() {
    scratch!(s);
    let gone = subject("erase-me");
    let kept = subject("keep-me");
    for who in [&gone, &kept] {
        s.record_event(&NewEvent::refused(who, "signup_closed").unwrap(), T0)
            .unwrap();
        s.record_event(
            &NewEvent::refused(who, "signup_closed").unwrap(),
            T0 + 86_400_000,
        )
        .unwrap();
    }
    let mut sql = s.sql();
    let before = sql.number("select count(*) from auth_events");
    assert_eq!(s.forget_subject(&gone).unwrap(), 2);
    assert_eq!(
        s.forget_subject(&gone).unwrap(),
        0,
        "a second erasure finds nothing"
    );
    assert_eq!(
        sql.number("select count(*) from auth_events"),
        before,
        "the rows stay"
    );
    assert_eq!(
        sql.number("select count(*) from auth_events where subject = 'erase-me'"),
        0
    );
    assert_eq!(
        sql.number("select count(*) from auth_events where subject = 'keep-me'"),
        2
    );
    assert_eq!(
        sql.number("select count(*) from auth_events where subject is null and kind = 'sign_in_refused' and code = 'signup_closed'"),
        2
    );
    assert_eq!(s.refused(10).unwrap().len(), 1);
}

#[test]
fn the_table_refuses_every_edit_but_the_erasure_and_the_removal_of_old_rows() {
    scratch!(s);
    let mut sql = s.sql();
    let now = db_now(&mut sql);
    let old = now - EVENT_RETENTION_MS - 1_000;
    let young = now - EVENT_RETENTION_MS + 3_600_000;
    sql.exec(&format!("insert into auth_events (kind, code, at_ms) values ('sign_out', 'old', {old}), ('sign_out', 'young', {young}), ('sign_out', 'new', {now})")).unwrap();
    sql.exec(&format!("insert into auth_events (kind, code, subject, at_ms) values ('sign_in_refused', 'r', 'sub', {now})")).unwrap();
    for statement in [
        "update auth_events set code = 'other' where code = 'new'",
        "update auth_events set at_ms = 1 where code = 'new'",
        "update auth_events set kind = 'sign_in' where code = 'new'",
        "update auth_events set person_id = 'per_aaaaaaaaaaaaaaaaaaaa' where code = 'new'",
        "update auth_events set subject = 'x' where code = 'r'",
        "update auth_events set subject = null, code = 'changed' where code = 'r'",
        "update auth_events set subject = null where code = 'new'",
        "delete from auth_events where code = 'new'",
        "delete from auth_events where code = 'young'",
        "delete from auth_events",
        "truncate auth_events",
    ] {
        let e = sql.exec(statement).expect_err(statement);
        assert!(e.contains("append-only"), "{statement}: {e}");
    }
    assert_eq!(
        sql.number("select count(*) from auth_events"),
        4,
        "nothing moved"
    );
    sql.exec("update auth_events set subject = null where code = 'r'")
        .unwrap();
    sql.exec("delete from auth_events where code = 'old'")
        .unwrap();
    assert_eq!(sql.number("select count(*) from auth_events"), 3);
}

#[test]
fn the_janitor_removes_events_older_than_ninety_days_and_never_a_younger_one() {
    scratch!(s);
    let mut sql = s.sql();
    let now = db_now(&mut sql);
    let day = 86_400_000;
    for (code, age_days) in [
        ("d100", 100),
        ("d91", 91),
        ("d90m", 90),
        ("d89", 89),
        ("d1", 1),
    ] {
        let at = if code == "d90m" {
            now - EVENT_RETENTION_MS + 60_000
        } else {
            now - age_days * day
        };
        sql.exec(&format!(
            "insert into auth_events (kind, code, at_ms) values ('sign_out', '{code}', {at})"
        ))
        .unwrap();
    }
    // A test clock far ahead of the database's must not make the janitor ask for what the table refuses.
    let removed = s.purge_events(u64::MAX >> 2).unwrap();
    assert_eq!(removed, 2, "only the two past 90 days");
    let left = sql
        .text("select string_agg(code, ',' order by code) from auth_events")
        .unwrap();
    assert_eq!(left, "d1,d89,d90m");
    assert_eq!(s.purge_events(now).unwrap(), 0);
}

#[test]
fn a_logout_token_is_taken_once_while_it_can_be_read_and_the_set_is_cleaned() {
    scratch!(s);
    let until = T0 + 10 * MINUTE;
    assert!(s.remember_jti(ISSUER, "jti-1", until, T0).unwrap());
    assert!(
        !s.remember_jti(ISSUER, "jti-1", until, T0 + 1).unwrap(),
        "a replay"
    );
    assert!(
        s.remember_jti(ISSUER, "jti-2", until, T0).unwrap(),
        "another token"
    );
    assert!(
        s.remember_jti("https://other.example/", "jti-1", until, T0)
            .unwrap(),
        "another issuer"
    );
    assert!(
        !s.remember_jti(ISSUER, "jti-1", until, until - 1).unwrap(),
        "until the last instant it could be read"
    );
    assert!(
        s.remember_jti(ISSUER, "jti-1", until + 20 * MINUTE, until)
            .unwrap(),
        "after it ran out it is a new token"
    );
    let cleaned = s.clean(until + 1, &SessionLimits::default()).unwrap();
    assert_eq!(
        cleaned.jtis, 2,
        "the two that ran out; the one taken again stays"
    );
    assert_eq!(s.sql().number("select count(*) from backchannel_jti"), 1);
}

#[test]
fn one_pass_of_the_janitor_cleans_sessions_attempts_jtis_and_events_and_keeps_grants() {
    scratch!(s);
    let mut sql = s.sql();
    let who = person(&mut s, 1);
    s.start_session(new_session(&who, 1), T0, &limits())
        .unwrap();
    s.begin_login(&attempt_name(1), new_attempt(1), T0).unwrap();
    s.admit_token(&claim(&who, "https://agent.example/c", T0), &ticket(1), T0)
        .unwrap();
    s.remember_jti(ISSUER, "j", T0 + MINUTE, T0).unwrap();
    sql.exec("insert into auth_events (kind, code, at_ms) values ('sign_out', 'old', 1000)")
        .unwrap();
    let before = s.clean(T0 + 1, &limits()).unwrap();
    assert_eq!(
        (
            before.purged.sessions,
            before.purged.attempts,
            before.jtis,
            before.events
        ),
        (0, 0, 0, 1)
    );
    let after = s.clean(T0 + 2 * DAY, &limits()).unwrap();
    assert_eq!(
        (after.purged.sessions, after.purged.attempts, after.jtis),
        (1, 1, 1)
    );
    assert_eq!(
        sql.number("select count(*) from agent_grants"),
        1,
        "grants are never removed"
    );
    assert_eq!(sql.number("select count(*) from people"), 1);
}
