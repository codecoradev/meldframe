//! The auth log (ADR-0022, "Auth log"): what happened to a sign-in, a session or a grant, as ids and codes only.
//!
//! No address, token, email or name is a column; the one text of a person is the subject of a refused sign-in, an
//! opaque id, kept so the owner can read who was refused and allow them.
//!
//! Refused sign-ins are bounded twice, so a flood cannot fill the table: one row for each subject for each UTC day (a
//! unique index, so even a second writer that raced the first cannot add one) and at most [`MAX_REFUSED_PER_DAY`] a
//! day over all subjects, counted and inserted under one lock. A person's erasure removes their subject from the rows
//! that hold it and nothing else (the one update the guard of the table allows).

use meldframe_identity::{GrantId, IdentityError, PersonId, Subject, WorkspaceId};
use sqlx::Row;

use crate::PgIdentity;
use crate::db::{from_ms, lock, time, unavailable};

/// The most refused sign-ins the log takes in one UTC day, over all subjects.
pub const MAX_REFUSED_PER_DAY: usize = 1_000;

/// The milliseconds of a UTC day, the unit of the `day` column of the table.
const DAY_MS: u64 = 86_400_000;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// A person signed in.
    SignIn,
    /// A sign-in was refused (the code says why).
    SignInRefused,
    /// A person signed out.
    SignOut,
    /// A back-channel logout ended sessions.
    BackChannelEnd,
    /// A token made a pending grant.
    GrantCreated,
    /// A person approved a grant.
    GrantApproved,
    /// A person revoked a grant, or denied one.
    GrantRevoked,
    /// A person allowed a client again.
    GrantAllowedAgain,
    /// A token was refused for its grant (`grant_revoked`, `grant_pending`, `grant_requires_sign_in`, `grant_limit`).
    GrantRefused,
    /// The identity provider's revoke answered or gave up.
    IdpRevoke,
}

impl EventKind {
    /// Every kind, in the order the column's check lists them.
    pub const ALL: [EventKind; 10] = [
        EventKind::SignIn,
        EventKind::SignInRefused,
        EventKind::SignOut,
        EventKind::BackChannelEnd,
        EventKind::GrantCreated,
        EventKind::GrantApproved,
        EventKind::GrantRevoked,
        EventKind::GrantAllowedAgain,
        EventKind::GrantRefused,
        EventKind::IdpRevoke,
    ];

    /// The word the column holds.
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::SignIn => "sign_in",
            EventKind::SignInRefused => "sign_in_refused",
            EventKind::SignOut => "sign_out",
            EventKind::BackChannelEnd => "back_channel_end",
            EventKind::GrantCreated => "grant_created",
            EventKind::GrantApproved => "grant_approved",
            EventKind::GrantRevoked => "grant_revoked",
            EventKind::GrantAllowedAgain => "grant_allowed_again",
            EventKind::GrantRefused => "grant_refused",
            EventKind::IdpRevoke => "idp_revoke",
        }
    }

    /// The kind a word names, or nothing for a word that is not ours.
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == word)
    }
}

/// A code is 1 to 64 characters of `a-z`, `0-9` and `_`: a word of ours, never text from outside.
fn code_ok(code: &str) -> bool {
    (1..=64).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// One event to write. It holds ids and a code; the only free text is the subject of a refused sign-in, which is
/// the already checked [`Subject`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEvent {
    kind: EventKind,
    person: Option<PersonId>,
    workspace: Option<WorkspaceId>,
    grant: Option<GrantId>,
    code: String,
    subject: Option<String>,
}

impl NewEvent {
    /// An event of `kind` with a `code`, or nothing when the code is not 1 to 64 characters of `a-z`, `0-9` and `_`.
    /// A refused sign-in is made with [`NewEvent::refused`], which is the one kind that holds a subject.
    pub fn new(kind: EventKind, code: &str) -> Option<Self> {
        if kind == EventKind::SignInRefused || !code_ok(code) {
            return None;
        }
        Some(NewEvent {
            kind,
            person: None,
            workspace: None,
            grant: None,
            code: code.to_owned(),
            subject: None,
        })
    }

    /// A refused sign-in of `subject` (its `sub`, not the issuer: one provider is configured) with the code of the
    /// refusal, or nothing for a bad code.
    pub fn refused(subject: &Subject, code: &str) -> Option<Self> {
        if !code_ok(code) {
            return None;
        }
        Some(NewEvent {
            kind: EventKind::SignInRefused,
            person: None,
            workspace: None,
            grant: None,
            code: code.to_owned(),
            subject: Some(subject.subject().to_owned()),
        })
    }

    /// The person it was about.
    pub fn of_person(mut self, person: &PersonId) -> Self {
        self.person = Some(person.clone());
        self
    }

    /// The workspace it was in.
    pub fn in_workspace(mut self, workspace: &WorkspaceId) -> Self {
        self.workspace = Some(workspace.clone());
        self
    }

    /// The grant it was about.
    pub fn about_grant(mut self, grant: &GrantId) -> Self {
        self.grant = Some(grant.clone());
        self
    }

    /// What happened.
    pub fn kind(&self) -> EventKind {
        self.kind
    }

    /// The person it was about, if it was about one.
    pub fn person(&self) -> Option<&PersonId> {
        self.person.as_ref()
    }

    /// The workspace it was in, if it was in one.
    pub fn workspace(&self) -> Option<&WorkspaceId> {
        self.workspace.as_ref()
    }

    /// The grant it was about, if it was about one.
    pub fn grant(&self) -> Option<&GrantId> {
        self.grant.as_ref()
    }

    /// The code of the event.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The subject of a refused sign-in: the only text of a person an event holds.
    pub fn subject(&self) -> Option<&str> {
        self.subject.as_deref()
    }
}

/// What writing an event came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// The row is written.
    Written,
    /// A refused sign-in of a subject that has a row for this day already: nothing was added.
    AlreadyToday,
    /// The log holds [`MAX_REFUSED_PER_DAY`] refused sign-ins for this day: nothing was added.
    DayFull,
}

/// A row of the log as it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthEvent {
    /// What happened.
    pub kind: EventKind,
    /// The person, when the event is about one.
    pub person: Option<PersonId>,
    /// The workspace.
    pub workspace: Option<WorkspaceId>,
    /// The grant.
    pub grant: Option<GrantId>,
    /// The code.
    pub code: String,
    /// The subject of a refused sign-in, until the person's erasure.
    pub subject: Option<String>,
    /// When, in milliseconds since the Unix epoch.
    pub at_ms: u64,
}

/// A subject that was refused sign-up, for the owner to read and allow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The subject (`sub`).
    pub subject: String,
    /// When it was last refused.
    pub at_ms: u64,
}

fn event_of(row: &sqlx::postgres::PgRow) -> Result<AuthEvent, IdentityError> {
    let bad = |_| IdentityError::Unavailable;
    let opt = |column: &str| row.try_get::<Option<String>, _>(column).map_err(bad);
    Ok(AuthEvent {
        kind: EventKind::parse(&row.try_get::<String, _>("kind").map_err(bad)?)
            .ok_or(IdentityError::Unavailable)?,
        person: opt("person_id")?
            .map(|t| PersonId::parse(&t).map_err(|_| IdentityError::Unavailable))
            .transpose()?,
        workspace: opt("workspace_id")?
            .map(|t| WorkspaceId::parse(&t).map_err(|_| IdentityError::Unavailable))
            .transpose()?,
        grant: opt("grant_id")?
            .map(|t| GrantId::parse(&t).map_err(|_| IdentityError::Unavailable))
            .transpose()?,
        code: row.try_get("code").map_err(bad)?,
        subject: opt("subject")?,
        at_ms: from_ms(row.try_get("at_ms").map_err(bad)?),
    })
}

const EVENT_COLS: &str = "kind, person_id, workspace_id, grant_id, code, subject, at_ms";

impl PgIdentity {
    pub(crate) async fn record_event_async(
        &self,
        event: &NewEvent,
        now_ms: u64,
    ) -> Result<Recorded, IdentityError> {
        let at = time(now_ms)?;
        let mut tx = self.begin().await?;
        let refused = event.kind == EventKind::SignInRefused;
        if refused {
            // Count and insert under one lock, so two refusals at once cannot pass the cap of the day.
            lock(&mut tx, "identity-refused-events").await?;
            let today: i64 = sqlx::query_scalar(
                "select count(*) from auth_events where kind = 'sign_in_refused' and day = $1 / 86400000",
            )
            .bind(at)
            .fetch_one(&mut *tx)
            .await
            .map_err(unavailable)?;
            if usize::try_from(today).unwrap_or(usize::MAX) >= MAX_REFUSED_PER_DAY {
                return Ok(Recorded::DayFull);
            }
        }
        let done = sqlx::query(
            "insert into auth_events (kind, person_id, workspace_id, grant_id, code, subject, at_ms) \
             values ($1, $2, $3, $4, $5, $6, $7) on conflict do nothing",
        )
        .bind(event.kind.as_str())
        .bind(event.person.as_ref().map(PersonId::as_str))
        .bind(event.workspace.as_ref().map(WorkspaceId::as_str))
        .bind(event.grant.as_ref().map(GrantId::as_str))
        .bind(&event.code)
        .bind(event.subject.as_deref())
        .bind(at)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        if done.rows_affected() == 0 {
            Ok(Recorded::AlreadyToday)
        } else {
            Ok(Recorded::Written)
        }
    }

    pub(crate) async fn events_of_async(
        &self,
        person: &PersonId,
        limit: usize,
    ) -> Result<Vec<AuthEvent>, IdentityError> {
        let rows = sqlx::query(&format!(
            "select {EVENT_COLS} from auth_events where person_id = $1 order by id limit $2"
        ))
        .bind(person.as_str())
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(self.pool())
        .await
        .map_err(unavailable)?;
        rows.iter().map(event_of).collect()
    }

    pub(crate) async fn refused_async(&self, limit: usize) -> Result<Vec<Refused>, IdentityError> {
        let rows = sqlx::query(
            "select subject, max(at_ms) as at_ms from auth_events where kind = 'sign_in_refused' and subject is not null \
             group by subject order by max(at_ms) desc, subject limit $1",
        )
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(self.pool())
        .await
        .map_err(unavailable)?;
        rows.iter()
            .map(|row| {
                Ok(Refused {
                    subject: row
                        .try_get("subject")
                        .map_err(|_| IdentityError::Unavailable)?,
                    at_ms: from_ms(
                        row.try_get("at_ms")
                            .map_err(|_| IdentityError::Unavailable)?,
                    ),
                })
            })
            .collect()
    }

    pub(crate) async fn forget_subject_async(
        &self,
        subject: &Subject,
    ) -> Result<u64, IdentityError> {
        let done = sqlx::query(
            "update auth_events set subject = null where kind = 'sign_in_refused' and subject = $1",
        )
        .bind(subject.subject())
        .execute(self.pool())
        .await
        .map_err(unavailable)?;
        Ok(done.rows_affected())
    }
}

/// The UTC day of a time, the unit of "one for each subject for each day".
pub fn day_of(at_ms: u64) -> u64 {
    at_ms / DAY_MS
}
