//! The words of the admin command line, read once into a [`Command`]: nothing here touches a store.

use super::run::AdminError;
use meldframe_identity::PersonId;

/// What the command line says, for people who get it wrong.
pub const USAGE: &str = "usage: meldframe-server admin disable-person <person_id> | list-refused [--limit N] | allow-subject <subject>";

/// The most rows `list-refused` prints (the log keeps at most 1,000 refused sign-ins a day).
const MOST_LISTED: usize = 500;
/// How many it prints when it is not told.
const DEFAULT_LISTED: usize = 50;

/// One admin command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// End the person's sessions and grants and refuse their sign-in.
    DisablePerson(PersonId),
    /// Print the subjects that were refused sign-up, the latest first, at most `limit`.
    ListRefused {
        /// The most rows.
        limit: usize,
    },
    /// Put a subject on the allow-list.
    AllowSubject(String),
}

/// Reads the words after `admin`. A word that is not one of ours, a missing or extra argument and a number that is not
/// 1 to 500 are [`AdminError::Usage`].
pub fn parse(args: &[String]) -> Result<Command, AdminError> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["disable-person", id] => PersonId::parse(id)
            .map(Command::DisablePerson)
            .map_err(|_| AdminError::Usage("that is not a person id")),
        ["list-refused"] => Ok(Command::ListRefused {
            limit: DEFAULT_LISTED,
        }),
        ["list-refused", "--limit", n] => match n.parse::<usize>() {
            Ok(limit) if (1..=MOST_LISTED).contains(&limit) => Ok(Command::ListRefused { limit }),
            _ => Err(AdminError::Usage("--limit takes a number from 1 to 500")),
        },
        ["allow-subject", subject] if !subject.is_empty() => {
            Ok(Command::AllowSubject((*subject).to_owned()))
        }
        _ => Err(AdminError::Usage(USAGE)),
    }
}
