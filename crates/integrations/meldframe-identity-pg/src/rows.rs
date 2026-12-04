//! A row of the schema as the value of the seam, and the columns each query reads.
//!
//! A row whose text is not the shape this crate writes (an id, a word, a client) is not understood:
//! [`IdentityError::Unavailable`], never a guess, and never a value that the typed constructors would have refused.

use meldframe_identity::{
    ClientId, EndReason, Ended, Grant, GrantId, GrantState, IdentityError, IdpRevoke, Membership,
    Person, PersonId, RevokeReason, Role, Session, SessionName, Subject, TierCap, Workspace,
    WorkspaceId,
};
use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::db::from_ms;

pub(crate) const PERSON_COLS: &str = "id, issuer, subject, display_name, disabled_at_ms";
pub(crate) const SESSION_COLS: &str = "seq, id_hash, person_id, workspace_id, idp_sid, created_ms, last_seen_ms, ended_at_ms, end_reason";
pub(crate) const GRANT_COLS: &str = "id, person_id, workspace_id, client_id, label, state, cap, created_ms, last_used_ms, revoked_ms, \
     revoke_reason, confirmed_ms, idp_revoke, attempts, next_attempt_ms, not_before_ms";

/// A column that cannot be read as what the schema says it is.
fn bad<E>(_: E) -> IdentityError {
    IdentityError::Unavailable
}

fn get<'r, T: sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>>(
    row: &'r PgRow,
    column: &str,
) -> Result<T, IdentityError> {
    row.try_get(column).map_err(bad)
}

fn ms_of(row: &PgRow, column: &str) -> Result<u64, IdentityError> {
    get::<i64>(row, column).map(from_ms)
}

fn opt_ms(row: &PgRow, column: &str) -> Result<Option<u64>, IdentityError> {
    Ok(get::<Option<i64>>(row, column)?.map(from_ms))
}

pub(crate) fn person_id(row: &PgRow, column: &str) -> Result<PersonId, IdentityError> {
    PersonId::parse(&get::<String>(row, column)?).map_err(bad)
}

pub(crate) fn workspace_id(row: &PgRow, column: &str) -> Result<WorkspaceId, IdentityError> {
    WorkspaceId::parse(&get::<String>(row, column)?).map_err(bad)
}

pub(crate) fn grant_id(row: &PgRow, column: &str) -> Result<GrantId, IdentityError> {
    GrantId::parse(&get::<String>(row, column)?).map_err(bad)
}

pub(crate) fn person_of(row: &PgRow) -> Result<Person, IdentityError> {
    Ok(Person {
        id: person_id(row, "id")?,
        subject: Subject::new(
            &get::<String>(row, "issuer")?,
            &get::<String>(row, "subject")?,
        )
        .map_err(bad)?,
        display_name: get(row, "display_name")?,
        disabled_at_ms: opt_ms(row, "disabled_at_ms")?,
    })
}

pub(crate) fn workspace_of(row: &PgRow) -> Result<Workspace, IdentityError> {
    Ok(Workspace {
        id: workspace_id(row, "id")?,
        name: get(row, "name")?,
        owner: person_id(row, "owner_id")?,
    })
}

pub(crate) fn membership_of(row: &PgRow) -> Result<Membership, IdentityError> {
    let role = match get::<String>(row, "role")?.as_str() {
        "owner" => Role::Owner,
        _ => return Err(IdentityError::Unavailable),
    };
    Ok(Membership {
        workspace: workspace_id(row, "workspace_id")?,
        person: person_id(row, "person_id")?,
        role,
    })
}

pub(crate) fn session_name(row: &PgRow, column: &str) -> Result<SessionName, IdentityError> {
    SessionName::parse(&get::<String>(row, column)?).map_err(bad)
}

pub(crate) fn session_of(row: &PgRow) -> Result<Session, IdentityError> {
    let ended = match (
        opt_ms(row, "ended_at_ms")?,
        get::<Option<String>>(row, "end_reason")?,
    ) {
        (None, None) => None,
        (Some(at_ms), Some(word)) => Some(Ended {
            at_ms,
            reason: EndReason::parse(&word).ok_or(IdentityError::Unavailable)?,
        }),
        _ => return Err(IdentityError::Unavailable),
    };
    Ok(Session {
        name: session_name(row, "id_hash")?,
        person: person_id(row, "person_id")?,
        workspace: workspace_id(row, "workspace_id")?,
        idp_sid: get(row, "idp_sid")?,
        created_ms: ms_of(row, "created_ms")?,
        last_seen_ms: ms_of(row, "last_seen_ms")?,
        ended,
    })
}

pub(crate) fn grant_of(row: &PgRow) -> Result<Grant, IdentityError> {
    let reason = match get::<Option<String>>(row, "revoke_reason")? {
        None => None,
        Some(word) => Some(RevokeReason::parse(&word).ok_or(IdentityError::Unavailable)?),
    };
    Ok(Grant {
        id: grant_id(row, "id")?,
        person: person_id(row, "person_id")?,
        workspace: workspace_id(row, "workspace_id")?,
        client: ClientId::new(&get::<String>(row, "client_id")?).map_err(bad)?,
        label: get(row, "label")?,
        state: GrantState::parse(&get::<String>(row, "state")?)
            .ok_or(IdentityError::Unavailable)?,
        cap: TierCap::from_stored(&get::<String>(row, "cap")?),
        created_ms: ms_of(row, "created_ms")?,
        last_used_ms: opt_ms(row, "last_used_ms")?,
        revoked_ms: opt_ms(row, "revoked_ms")?,
        revoke_reason: reason,
        confirmed_ms: opt_ms(row, "confirmed_ms")?,
        idp_revoke: IdpRevoke::parse(&get::<String>(row, "idp_revoke")?)
            .ok_or(IdentityError::Unavailable)?,
        attempts: u32::try_from(get::<i32>(row, "attempts")?).unwrap_or(0),
        next_attempt_ms: opt_ms(row, "next_attempt_ms")?,
        not_before_ms: opt_ms(row, "not_before_ms")?,
    })
}
