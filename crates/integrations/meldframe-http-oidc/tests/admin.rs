//! `meldframe-server admin ...` (ADR-0022, slice 12) over the memory store: the commands, the words of the command
//! line, and what they print. The Postgres run of the same scenarios is `admin_pg.rs`.

mod common;

use common::admin::*;
use common::signin::*;
use meldframe_http_oidc::admin::{AdminError, Command, USAGE, parse};
use meldframe_identity::{PersonId, SignupPolicy};
use meldframe_identity_pg::EventKind;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

#[tokio::test]
async fn disable_person_ends_the_sessions_and_the_grants_and_says_what_it_cannot_reach() {
    let w = world().await;
    let rows = |person: &PersonId| {
        w.log
            .events()
            .into_iter()
            .filter(|e| e.person.as_ref() == Some(person))
            .map(|e| (e.kind, e.code))
            .collect()
    };
    disable_scenario(&w, rows).await;
}

#[tokio::test]
async fn list_refused_and_allow_subject_take_a_subject_from_refused_to_signed_in() {
    let w = start(Setup::new(SignupPolicy::Allowlist)).await;
    refused_scenario(&w).await;
}

#[tokio::test]
async fn list_refused_lists_the_latest_first_cleans_what_it_prints_and_honours_the_limit() {
    let w = start(Setup::new(SignupPolicy::Allowlist)).await;
    for (n, sub) in ["gh_a", "gh_b", "gh_c"].iter().enumerate() {
        w.idp.control().person(Some(meldframe_fake_idp::Person {
            sub: (*sub).to_owned(),
            name: "Name".to_owned(),
        }));
        w.time.advance(10 + n as u64);
        let mut b = Browser::new();
        assert!(b.sign_in(&w).await.login_error().is_some());
    }
    let (result, out) = run(&w, &["list-refused"]);
    assert_eq!(result, Ok(()));
    let subjects: Vec<&str> = out.lines().filter_map(|l| l.split('\t').nth(1)).collect();
    assert_eq!(subjects, ["gh_c", "gh_b", "gh_a"], "{out}");

    let (_, out) = run(&w, &["list-refused", "--limit", "2"]);
    assert_eq!(out.lines().count(), 3, "two rows and the count: {out}");
    assert!(out.contains("2 refused subjects"));

    // The log may hold a subject with a terminal escape in it from an older build; what is printed is cleaned.
    let shown = meldframe_text::label("gh_\u{1b}[31mred\u{202e}", 128);
    assert!(
        !shown.contains('\u{1b}') && !shown.contains('\u{202e}'),
        "{shown:?}"
    );
}

#[tokio::test]
async fn allow_subject_refuses_a_subject_the_store_refuses_and_a_server_with_no_provider() {
    let w = world().await;
    for bad in ["gh_\u{202e}x", "gh_\u{200b}x", &"x".repeat(5000)] {
        let (result, _) = run(&w, &["allow-subject", bad]);
        assert_eq!(result, Err(AdminError::BadSubject), "{bad:?}");
    }
    // No issuer configured: the command has no provider to name.
    let mut store = meldframe_identity::MemoryIdentity::new();
    let log = meldframe_http_oidc::MemoryLog::new();
    let mut out = Vec::new();
    let command = parse(&args(&["allow-subject", "gh_x"])).unwrap();
    let result = meldframe_http_oidc::admin::execute(&command, "", &mut store, &log, 0, &mut out);
    assert_eq!(result, Err(AdminError::BadSubject));
}

#[test]
fn the_command_line_is_read_strictly() {
    let id = PersonId::from_entropy(&[3; meldframe_identity::ID_ENTROPY]);
    assert_eq!(
        parse(&args(&["disable-person", id.as_str()])),
        Ok(Command::DisablePerson(id.clone()))
    );
    assert_eq!(
        parse(&args(&["list-refused"])),
        Ok(Command::ListRefused { limit: 50 })
    );
    assert_eq!(
        parse(&args(&["list-refused", "--limit", "500"])),
        Ok(Command::ListRefused { limit: 500 })
    );
    assert_eq!(
        parse(&args(&["allow-subject", "gh_1"])),
        Ok(Command::AllowSubject("gh_1".to_owned()))
    );
    let usage = Err(AdminError::Usage(USAGE));
    for bad in [
        vec![],
        vec!["disable-person"],
        vec!["disable-person", "a", "b"],
        vec!["list-refused", "--limit"],
        vec!["list-refused", "5"],
        vec!["list-refused", "--limit", "5", "extra"],
        vec!["allow-subject"],
        vec!["allow-subject", ""],
        vec!["allow-subject", "a", "b"],
        vec!["enable-person", "x"],
        vec!["DISABLE-PERSON", id.as_str()],
    ] {
        assert_eq!(parse(&args(&bad)), usage, "{bad:?}");
    }
    for limit in ["0", "501", "-1", "abc", "", "1e2", " 5"] {
        assert!(
            matches!(
                parse(&args(&["list-refused", "--limit", limit])),
                Err(AdminError::Usage(_))
            ),
            "{limit:?}"
        );
    }
    assert!(matches!(
        parse(&args(&["disable-person", "not-an-id"])),
        Err(AdminError::Usage(_))
    ));
    assert_eq!(AdminError::Usage("x").exit_code(), 2);
    assert_eq!(AdminError::NoSuchPerson.exit_code(), 1);
}

#[test]
fn nothing_but_an_admin_command_line_is_taken_by_the_entry() {
    let line = |words: &[&str]| {
        words
            .iter()
            .map(|w| (*w).to_owned())
            .collect::<Vec<String>>()
    };
    for not_admin in [
        line(&["meldframe-server"]),
        line(&["meldframe-server", "serve"]),
        line(&["meldframe-server", "ADMIN", "list-refused"]),
        line(&["admin", "list-refused"]),
    ] {
        assert_eq!(
            meldframe_http_oidc::admin::from_args(&not_admin),
            None,
            "{not_admin:?}"
        );
    }
}

#[test]
fn an_admin_command_with_no_database_or_a_bad_line_is_refused_with_the_exit_code_of_a_usage_error()
{
    // `DATABASE_URL` is read from the environment of the test process, which these two cases do not set: a bad line is
    // refused before the environment is read, and a good line with no database is refused as setup.
    let bad =
        meldframe_http_oidc::admin::from_args(&args(&["meldframe-server", "admin", "nonsense"]));
    assert_eq!(bad, Some(2));
    if std::env::var_os("DATABASE_URL").is_none() {
        let no_db = meldframe_http_oidc::admin::from_args(&args(&[
            "meldframe-server",
            "admin",
            "list-refused",
        ]));
        assert_eq!(no_db, Some(2));
    }
}

#[tokio::test]
async fn an_event_kind_written_by_disable_is_one_the_log_knows() {
    // The codes and kinds the command writes are ones `NewEvent` takes: a rejected code would be a row silently lost.
    for (kind, code) in [
        (EventKind::SignOut, "person_disabled"),
        (EventKind::GrantRevoked, "person_disabled"),
    ] {
        assert!(meldframe_identity_pg::NewEvent::new(kind, code).is_some());
    }
}
