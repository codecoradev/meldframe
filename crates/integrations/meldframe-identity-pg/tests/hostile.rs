//! Hostile values: oversize, NUL, hidden and bidirectional characters, SQL and pattern syntax. The typed values of the
//! seam refuse most of them before a statement exists; what gets through is bound as a parameter and read back
//! exactly; and a row that was written by hand and is not in the shape this crate writes is not understood, never
//! guessed.

mod pg_common;

use meldframe_identity::{
    ClientId, IdentityError, IdentityStore, NewSession, SessionName, SignIn, Subject,
};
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
fn a_subject_with_a_hidden_or_control_character_or_the_wrong_size_never_reaches_the_database() {
    scratch!(s);
    let bad = [
        "".to_owned(),
        "a\0b".to_owned(),
        "a\u{202e}b".to_owned(),
        "a\u{200b}b".to_owned(),
        "a\u{feff}b".to_owned(),
        "a\nb".to_owned(),
        "a\tb".to_owned(),
        "a\u{85}b".to_owned(),
        "a\u{2028}b".to_owned(),
        "x".repeat(256),
    ];
    for sub in &bad {
        assert!(Subject::new(ISSUER, sub).is_err(), "{sub:?}");
    }
    assert!(Subject::new("", "sub").is_err());
    assert!(Subject::new("https://i\u{200b}d.example/", "sub").is_err());
    assert!(Subject::new(&format!("https://{}", "i".repeat(520)), "sub").is_err());
    assert_eq!(s.sql().number("select count(*) from people"), 0);
}

#[test]
fn the_longest_subject_and_issuer_are_stored_and_read_back_exactly() {
    scratch!(s);
    let sub = "s".repeat(255);
    let issuer = format!("https://{}", "i".repeat(504));
    let who = s
        .sign_in(SignIn::new(
            Subject::new(&issuer, &sub).unwrap(),
            "Ada",
            ids(1),
            OPEN,
        ))
        .unwrap();
    let read = s.person_by_subject(&who.person.subject).unwrap().unwrap();
    assert_eq!(read.subject.subject(), sub);
    assert_eq!(read.subject.issuer(), issuer);
}

#[test]
fn a_subject_that_is_sql_or_pattern_syntax_is_a_plain_value() {
    scratch!(s);
    let names = [
        "x'; drop table people; --",
        "100%",
        "user_1",
        "userX1",
        "back\\slash",
        "\"quoted\"",
        "a'||'b",
        "$1",
    ];
    let mut made = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let Ok(sub) = Subject::new(ISSUER, name) else {
            continue;
        };
        let who = s
            .sign_in(SignIn::new(sub, "Ada", ids(i as u8 + 1), OPEN))
            .unwrap();
        assert!(who.created, "{name:?}");
        made.push((*name, who));
    }
    assert!(
        made.len() >= 5,
        "the subjects the type accepts are the ones asked about"
    );
    for (name, who) in &made {
        let found = s.person_by_subject(&who.person.subject).unwrap().unwrap();
        assert_eq!(
            &found.id, &who.person.id,
            "{name:?} is exactly itself, not a pattern"
        );
    }
    assert_eq!(
        s.sql().number("select count(*) from people"),
        made.len() as i64,
        "the table is still there"
    );
}

#[test]
fn a_session_id_and_a_client_id_at_their_limits_and_over_them() {
    scratch!(s);
    let who = person(&mut s, 1);
    let at = NewSession::new(
        session_name(1),
        who.person.id.clone(),
        who.workspace.clone(),
        Some(&"s".repeat(255)),
    )
    .unwrap();
    let started = s.start_session(at, T0, &limits()).unwrap();
    assert_eq!(
        started.session.idp_sid.as_deref(),
        Some("s".repeat(255).as_str())
    );
    for sid in [
        "".to_owned(),
        "s".repeat(256),
        "a\0b".to_owned(),
        "a\u{202e}b".to_owned(),
        "a b\u{200b}".to_owned(),
    ] {
        assert!(
            NewSession::new(
                session_name(2),
                who.person.id.clone(),
                who.workspace.clone(),
                Some(&sid)
            )
            .is_err(),
            "{sid:?}"
        );
    }
    assert!(ClientId::new(&format!("https://{}", "c".repeat(2_040))).is_ok());
    for id in [
        "".to_owned(),
        "x".repeat(2_049),
        "a b".to_owned(),
        "a\0b".to_owned(),
        "a\u{200b}b".to_owned(),
        "caf\u{e9}".to_owned(),
    ] {
        assert_eq!(ClientId::new(&id), Err(IdentityError::BadClient), "{id:?}");
    }
    let long = format!("https://{}", "c".repeat(2_040));
    let grant = s
        .admit_token(&claim(&who, &long, T0), &ticket(1), T0)
        .unwrap();
    assert!(matches!(
        grant,
        meldframe_identity::Admission::Pending { created: true, .. }
    ));
    assert_eq!(
        s.grants_of(&who.person.id).unwrap()[0].client.as_str(),
        long
    );
}

#[test]
fn a_name_with_a_nul_or_the_wrong_shape_is_not_a_name() {
    for name in [
        "",
        "a\0b",
        &"a".repeat(63),
        &"a".repeat(65),
        &"A".repeat(64),
        &"g".repeat(64),
        "a b",
    ] {
        assert!(SessionName::parse(name).is_err(), "{name:?}");
    }
    assert!(SessionName::parse(&"a".repeat(64)).is_ok());
}

#[test]
fn a_row_written_by_hand_in_a_shape_this_crate_never_writes_is_not_understood() {
    scratch!(s);
    let who = person(&mut s, 1);
    let mut sql = s.sql();
    // A person whose subject holds a right-to-left override: the database allows it, the type does not.
    let hostile_id = format!("per_{}", "d".repeat(20));
    sql.exec(&format!(
        "insert into people (id, issuer, subject, display_name) values ('{hostile_id}', '{ISSUER}', 'a\u{202e}b', 'Eve')"
    ))
    .unwrap();
    let id = meldframe_identity::PersonId::parse(&hostile_id).unwrap();
    assert_eq!(
        s.person(&id),
        Err(IdentityError::Unavailable),
        "read as a failure, never as a person with that subject"
    );
    // The person that is sound is unaffected.
    assert!(s.person(&who.person.id).unwrap().is_some());
    // A grant whose cap word is not ours cannot be written (the check), and a stored cap read back keeps the least.
    let stored = meldframe_identity::TierCap::from_stored("delete,bogus");
    assert_eq!(
        stored.to_stored(),
        "delete",
        "a word that is not a tier counts for nothing"
    );
    assert_eq!(
        meldframe_identity::TierCap::from_stored("bogus"),
        meldframe_identity::TierCap::read_only()
    );
}

#[test]
fn a_display_name_is_stored_as_the_core_made_it_safe() {
    scratch!(s);
    let who = s
        .sign_in(SignIn::new(
            subject("u"),
            "Ada\u{202e} \u{200b}Lovelace\0",
            ids(1),
            OPEN,
        ))
        .unwrap();
    let read = s.person(&who.person.id).unwrap().unwrap();
    assert_eq!(read.display_name, who.person.display_name);
    assert!(
        !read
            .display_name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{202e}' | '\u{200b}'))
    );
    let stored = s.sql().text("select display_name from people").unwrap();
    assert_eq!(stored, read.display_name);
}
