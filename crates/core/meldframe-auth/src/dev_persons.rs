//! Which development tokens are people (ADR-0022, slice 14): the list the environment variable `MELDFRAME_REVIEWERS`
//! has become.
//!
//! ADR-0021 let only the actors of that list set a review, because a principal had no kind and an actor prefix cannot
//! be trusted. With the kind, the review check reads the kind (a person may, an agent never may), and the list has
//! one job left, which belongs to the development-token adapter and to nobody else: it says which entries of
//! `MELDFRAME_DEV_TOKENS` stand for a person, since a development token has no sign-in cookie to say so. The list has
//! no meaning for a cookie session or an OAuth token, whose kind comes from the credential.
//!
//! The match is exact and case-sensitive on the whole actor string. A `person:` prefix means nothing here either: an
//! entry is a person only if the list names its actor, and an actor the list does not name is an agent whatever it
//! looks like.
//!
//! The value is split on commas; each entry is trimmed of white space and an empty entry is ignored. An entry that is
//! not a valid actor (1 to 128 bytes, no control or hidden character) is an error, and so are more than
//! [`MAX_PERSONS`] entries. Unset or empty means no development token is a person.

use std::fmt;

/// The name of the environment variable. The name is older than the rule (it named who may review); it is kept so
/// that no script, `.env` file or document has to change with the rule.
pub const VAR: &str = "MELDFRAME_REVIEWERS";

/// The most entries a list may hold.
pub const MAX_PERSONS: usize = 32;

/// The actors whose development tokens are people; the default is none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DevPersons(Vec<String>);

/// A list that does not parse. The message says what is wrong and never repeats an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonsError(String);

impl fmt::Display for PersonsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for PersonsError {}

impl DevPersons {
    /// Parse a comma-separated list of actors.
    pub fn parse(spec: &str) -> Result<Self, PersonsError> {
        let entries: Vec<&str> = (spec.split(',').map(str::trim))
            .filter(|e| !e.is_empty())
            .collect();
        if entries.len() > MAX_PERSONS {
            return Err(PersonsError(format!(
                "at most {MAX_PERSONS} actors may be listed"
            )));
        }
        for (i, e) in entries.iter().enumerate() {
            if meldframe_text::actor(e).is_err() {
                return Err(PersonsError(format!(
                    "entry {} is not an actor: 1 to 128 bytes of text without control or hidden characters",
                    i + 1
                )));
            }
        }
        Ok(DevPersons(entries.into_iter().map(str::to_owned).collect()))
    }

    /// Whether `actor` is listed: an exact match of the whole string.
    pub fn contains(&self, actor: &str) -> bool {
        self.0.iter().any(|a| a == actor)
    }

    /// How many actors are listed.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// True when no actor is listed.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
