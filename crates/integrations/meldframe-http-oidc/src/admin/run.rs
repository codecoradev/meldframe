//! What each admin command does to a store and a log, with the time and the output given: the same function runs against
//! the memory store in a test and against Postgres from the command line.

use super::command::Command;
use crate::AuthLog;
use meldframe_identity::{IdentityError, IdentityStore, Subject};
use meldframe_identity_pg::{EventKind, NewEvent};
use std::fmt;
use std::io::Write;

/// Why a command did not finish. No variant holds a text from outside: a person's subject is never in one.
#[derive(Debug, PartialEq, Eq)]
pub enum AdminError {
    /// The command line was wrong; the words say how.
    Usage(&'static str),
    /// The environment lacks what the command needs.
    Setup(&'static str),
    /// There is no such person.
    NoSuchPerson,
    /// The subject breaks a rule of the store (a hidden character, too long) or no provider is configured.
    BadSubject,
    /// The store could not answer.
    Store,
    /// The output could not be written.
    Output,
}

impl AdminError {
    /// The exit code: 2 for a command line or an environment that needs fixing, 1 for what the store said.
    pub fn exit_code(&self) -> i32 {
        match self {
            AdminError::Usage(_) | AdminError::Setup(_) => 2,
            _ => 1,
        }
    }
}

impl fmt::Display for AdminError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdminError::Usage(words) | AdminError::Setup(words) => f.write_str(words),
            AdminError::NoSuchPerson => f.write_str("there is no such person"),
            AdminError::BadSubject => {
                f.write_str("the subject is not allowed, or MELDFRAME_OIDC_ISSUER is not set")
            }
            AdminError::Store => f.write_str("the store could not answer"),
            AdminError::Output => f.write_str("the output could not be written"),
        }
    }
}

impl From<std::io::Error> for AdminError {
    fn from(_: std::io::Error) -> Self {
        AdminError::Output
    }
}

/// Runs `command` at `now_ms` against `store` and `log`, writing what it did to `out`. `issuer` is the provider the
/// server is configured for (empty when none), the issuer of `allow-subject`.
pub fn execute<S: IdentityStore>(
    command: &Command,
    issuer: &str,
    store: &mut S,
    log: &dyn AuthLog,
    now_ms: u64,
    out: &mut dyn Write,
) -> Result<(), AdminError> {
    match command {
        Command::DisablePerson(person) => {
            let ended = store.disable(person, now_ms).map_err(|e| match e {
                IdentityError::UnknownPerson => AdminError::NoSuchPerson,
                _ => AdminError::Store,
            })?;
            let mut rows = Vec::new();
            if !ended.sessions.is_empty() {
                rows.push(NewEvent::new(EventKind::SignOut, "person_disabled"));
            }
            for grant in &ended.grants {
                rows.push(
                    NewEvent::new(EventKind::GrantRevoked, "person_disabled")
                        .map(|e| e.about_grant(grant)),
                );
            }
            for row in rows.into_iter().flatten() {
                if log.record(&row.of_person(person), now_ms).is_err() {
                    eprintln!("meldframe-server admin: the auth log did not take a row");
                }
            }
            writeln!(
                out,
                "disabled {}: {} sessions ended, {} grants revoked",
                person.as_str(),
                ended.sessions.len(),
                ended.grants.len()
            )?;
            if !ended.sessions.is_empty() {
                writeln!(
                    out,
                    "a running server keeps the sessions it has in memory until their limit or a restart"
                )?;
            }
            Ok(())
        }
        Command::ListRefused { limit } => {
            let rows = log.refused(*limit).map_err(|_| AdminError::Store)?;
            for row in &rows {
                // A subject is a checked text, and is still cleaned: a terminal reads what it prints.
                writeln!(
                    out,
                    "{}\t{}",
                    row.at_ms,
                    meldframe_text::label(&row.subject, 128)
                )?;
            }
            writeln!(
                out,
                "{} refused subjects (time in ms since the epoch, then the subject)",
                rows.len()
            )?;
            Ok(())
        }
        Command::AllowSubject(subject) => {
            let subject = Subject::new(issuer, subject).map_err(|_| AdminError::BadSubject)?;
            store
                .allow_subject(&subject)
                .map_err(|_| AdminError::Store)?;
            writeln!(out, "allowed; its next sign-in makes the person")?;
            Ok(())
        }
    }
}
