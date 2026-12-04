//! The three reads of a person that sessions, grants and sign-in all make, so that none of them reads the others.

use meldframe_identity::{IdentityError, Person, PersonId, Subject, WorkspaceId};
use sqlx::{PgConnection, Row};

use crate::db::unavailable;
use crate::rows::{PERSON_COLS, person_of, workspace_id as ws_id};

/// The person a subject signs in as, if there is one.
pub(crate) async fn person_by_subject(
    conn: &mut PgConnection,
    subject: &Subject,
) -> Result<Option<Person>, IdentityError> {
    let row = sqlx::query(&format!(
        "select {PERSON_COLS} from people where issuer = $1 and subject = $2"
    ))
    .bind(subject.issuer())
    .bind(subject.subject())
    .fetch_optional(conn)
    .await
    .map_err(unavailable)?;
    row.as_ref().map(person_of).transpose()
}

/// The workspace a person made at the first sign-in: their first membership.
pub(crate) async fn personal_workspace(
    conn: &mut PgConnection,
    person: &PersonId,
) -> Result<WorkspaceId, IdentityError> {
    let row = sqlx::query(
        "select workspace_id from memberships where person_id = $1 order by seq limit 1",
    )
    .bind(person.as_str())
    .fetch_optional(conn)
    .await
    .map_err(unavailable)?;
    // A person with no membership is a store that cannot be read as the seam says, not a refusal of the person.
    match row {
        Some(row) => ws_id(&row, "workspace_id"),
        None => Err(IdentityError::Unavailable),
    }
}

/// A person who exists and is not disabled; a disabled one is refused, an unknown one is nobody.
pub(crate) async fn enabled(
    conn: &mut PgConnection,
    person: &PersonId,
) -> Result<(), IdentityError> {
    let row =
        sqlx::query("select disabled_at_ms is not null as disabled from people where id = $1")
            .bind(person.as_str())
            .fetch_optional(conn)
            .await
            .map_err(unavailable)?;
    match row {
        None => Err(IdentityError::UnknownPerson),
        Some(row) if row.get::<bool, _>("disabled") => Err(IdentityError::Disabled),
        Some(_) => Ok(()),
    }
}
