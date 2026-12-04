//! Sign-in sessions: begin under the cap of ten, look up under the limits, touch, and the ways one ends.
//!
//! The limits are judged by the Rust of `meldframe-identity` and `meldframe-auth` (`Session::is_live`,
//! `Session::holds_slot`, `SessionLimits::live`), over the rows of one person or one name, so the row and the index of
//! the authenticator judge a session by one rule. Only the janitor's purge (`janitor.rs`) states the rule in SQL, and a
//! test holds it to this one at every boundary instant.
//!
//! A person's sessions are counted and the new one inserted under that person's lock, so two sign-ins at once cannot
//! make eleven. A touch and an end race harmlessly: the touch reads the row under a row lock and the guard of the schema
//! refuses to move the last use of a session that has ended.

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    EndReason, IdentityError, MAX_SESSIONS_PER_PERSON, NewSession, PersonId, Session, SessionName,
    Started, Subject,
};
use sqlx::{PgConnection, Row};

use crate::PgIdentity;
use crate::db::{Tx, is_taken, lock, person_lock, time, unavailable};
use crate::rows::{SESSION_COLS, session_name, session_of};

/// The sessions of a person that have not ended, oldest first (ties in the order they began), over their limits or not.
async fn open_of(
    conn: &mut PgConnection,
    person: &PersonId,
) -> Result<Vec<Session>, IdentityError> {
    let rows = sqlx::query(&format!(
        "select {SESSION_COLS} from sign_in_sessions where person_id = $1 and ended_at_ms is null order by created_ms, seq"
    ))
    .bind(person.as_str())
    .fetch_all(conn)
    .await
    .map_err(unavailable)?;
    rows.iter().map(session_of).collect()
}

/// End the sessions of a list of names that have not ended. The rows that this call ended are the ones it returns.
async fn end_names(
    tx: &mut Tx<'_>,
    names: &[String],
    now: i64,
    reason: EndReason,
) -> Result<u64, IdentityError> {
    let done = sqlx::query(
        "update sign_in_sessions set ended_at_ms = $2, end_reason = $3 where id_hash = any($1) and ended_at_ms is null",
    )
    .bind(names)
    .bind(now)
    .bind(reason.as_str())
    .execute(&mut **tx)
    .await
    .map_err(unavailable)?;
    Ok(done.rows_affected())
}

/// End every session of `person` that has not ended, and name them oldest first.
pub(crate) async fn end_open(
    tx: &mut Tx<'_>,
    person: &PersonId,
    now: i64,
    reason: EndReason,
) -> Result<Vec<SessionName>, IdentityError> {
    let rows = sqlx::query(
        "update sign_in_sessions set ended_at_ms = $2, end_reason = $3 \
         where person_id = $1 and ended_at_ms is null returning id_hash, created_ms, seq",
    )
    .bind(person.as_str())
    .bind(now)
    .bind(reason.as_str())
    .fetch_all(&mut **tx)
    .await
    .map_err(unavailable)?;
    named_in_order(&rows)
}

/// The names of rows that carry `id_hash`, `created_ms` and `seq`, oldest first.
fn named_in_order(rows: &[sqlx::postgres::PgRow]) -> Result<Vec<SessionName>, IdentityError> {
    let mut keyed = Vec::with_capacity(rows.len());
    for row in rows {
        let key = (row.get::<i64, _>("created_ms"), row.get::<i64, _>("seq"));
        keyed.push((key, session_name(row, "id_hash")?));
    }
    keyed.sort_by_key(|(key, _)| *key);
    Ok(keyed.into_iter().map(|(_, name)| name).collect())
}

impl PgIdentity {
    pub(crate) async fn start_session_async(
        &self,
        new: NewSession,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Started, IdentityError> {
        let now = time(now_ms)?;
        let mut tx = self.begin().await?;
        // The lock of the person: two sign-ins of one person, and a disabling of them, take turns.
        lock(&mut tx, &person_lock(new.person.as_str())).await?;
        crate::lookups::enabled(&mut tx, &new.person).await?;
        let member: bool = sqlx::query_scalar(
            "select exists (select 1 from memberships where person_id = $1 and workspace_id = $2)",
        )
        .bind(new.person.as_str())
        .bind(new.workspace.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        if !member {
            return Err(IdentityError::NotAMember);
        }
        let taken: bool =
            sqlx::query_scalar("select exists (select 1 from sign_in_sessions where id_hash = $1)")
                .bind(new.name.as_str())
                .fetch_one(&mut *tx)
                .await
                .map_err(unavailable)?;
        if taken {
            return Err(IdentityError::IdTaken);
        }
        let holding: Vec<Session> = open_of(&mut tx, &new.person)
            .await?
            .into_iter()
            .filter(|s| s.holds_slot(now_ms, limits))
            .collect();
        let excess = (holding.len() + 1).saturating_sub(MAX_SESSIONS_PER_PERSON);
        let evicted: Vec<SessionName> = holding.into_iter().take(excess).map(|s| s.name).collect();
        let names: Vec<String> = evicted.iter().map(|n| n.as_str().to_owned()).collect();
        end_names(&mut tx, &names, now, EndReason::Evicted).await?;
        let made = sqlx::query(
            "insert into sign_in_sessions (id_hash, person_id, workspace_id, idp_sid, created_ms, last_seen_ms) \
             values ($1, $2, $3, $4, $5, $5)",
        )
        .bind(new.name.as_str())
        .bind(new.person.as_str())
        .bind(new.workspace.as_str())
        .bind(new.idp_sid())
        .bind(now)
        .execute(&mut *tx)
        .await;
        match made {
            Ok(_) => {}
            // Another person's start of the same name won between the look and the insert.
            Err(e) if is_taken(&e) => return Err(IdentityError::IdTaken),
            Err(e) => return Err(unavailable(e)),
        }
        tx.commit().await.map_err(unavailable)?;
        let session = Session {
            name: new.name.clone(),
            person: new.person.clone(),
            workspace: new.workspace.clone(),
            idp_sid: new.idp_sid().map(str::to_owned),
            created_ms: now_ms,
            last_seen_ms: now_ms,
            ended: None,
        };
        Ok(Started { session, evicted })
    }

    pub(crate) async fn find_session_async(
        &self,
        name: &SessionName,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Option<Session>, IdentityError> {
        time(now_ms)?;
        let row = sqlx::query(&format!(
            "select {SESSION_COLS} from sign_in_sessions where id_hash = $1"
        ))
        .bind(name.as_str())
        .fetch_optional(self.pool())
        .await
        .map_err(unavailable)?;
        let session = row.as_ref().map(session_of).transpose()?;
        Ok(session.filter(|s| s.is_live(now_ms, limits)))
    }

    pub(crate) async fn sessions_of_async(
        &self,
        person: &PersonId,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Vec<Session>, IdentityError> {
        time(now_ms)?;
        let mut conn = self.pool().acquire().await.map_err(unavailable)?;
        let open = open_of(&mut conn, person).await?;
        Ok(open
            .into_iter()
            .filter(|s| s.is_live(now_ms, limits))
            .collect())
    }

    pub(crate) async fn touch_session_async(
        &self,
        name: &SessionName,
        at_ms: u64,
        limits: &SessionLimits,
    ) -> Result<(), IdentityError> {
        let at = time(at_ms)?;
        let mut tx = self.begin().await?;
        // The row lock orders a touch against an end: the touch reads the row as it is when it gets the lock.
        let row = sqlx::query(&format!(
            "select {SESSION_COLS} from sign_in_sessions where id_hash = $1 for update"
        ))
        .bind(name.as_str())
        .fetch_optional(&mut *tx)
        .await
        .map_err(unavailable)?;
        let Some(session) = row.as_ref().map(session_of).transpose()? else {
            return Ok(());
        };
        if session.is_live(at_ms, limits) {
            sqlx::query(
                "update sign_in_sessions set last_seen_ms = greatest(last_seen_ms, $2) where id_hash = $1 and ended_at_ms is null",
            )
            .bind(name.as_str())
            .bind(at)
            .execute(&mut *tx)
            .await
            .map_err(unavailable)?;
        }
        tx.commit().await.map_err(unavailable)
    }

    pub(crate) async fn end_session_async(
        &self,
        name: &SessionName,
        now_ms: u64,
    ) -> Result<bool, IdentityError> {
        let now = time(now_ms)?;
        let done = sqlx::query(
            "update sign_in_sessions set ended_at_ms = $2, end_reason = $3 where id_hash = $1 and ended_at_ms is null",
        )
        .bind(name.as_str())
        .bind(now)
        .bind(EndReason::SignedOut.as_str())
        .execute(self.pool())
        .await
        .map_err(unavailable)?;
        Ok(done.rows_affected() == 1)
    }

    pub(crate) async fn end_sessions_of_async(
        &self,
        person: &PersonId,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        let now = time(now_ms)?;
        let mut tx = self.begin().await?;
        let ended = end_open(&mut tx, person, now, EndReason::SignedOutEverywhere).await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(ended)
    }

    pub(crate) async fn end_for_logout_async(
        &self,
        issuer: &str,
        sub: Option<&str>,
        sid: Option<&str>,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        let now = time(now_ms)?;
        if sub.is_none() && sid.is_none() {
            return Err(IdentityError::NoLogoutTarget);
        }
        let mut tx = self.begin().await?;
        // The person a `sub` names, at this issuer: a subject that does not read as one names nobody.
        let named = match sub.and_then(|s| Subject::new(issuer, s).ok()) {
            Some(subject) => crate::lookups::person_by_subject(&mut tx, &subject)
                .await?
                .map(|p| p.id),
            None => None,
        };
        let mut ended: Vec<SessionName> = Vec::new();
        if let Some(sid) = sid {
            // A `sid` ends the sessions of this issuer that carry it, and, when the token has a `sub`, only that person's.
            let rows = sqlx::query(
                "select s.id_hash, s.created_ms, s.seq from sign_in_sessions s join people p on p.id = s.person_id \
                 where s.ended_at_ms is null and p.issuer = $1 and s.idp_sid = $2 \
                 and ($3::text is null or s.person_id = $3) and ($4 or $3::text is not null)",
            )
            .bind(issuer)
            .bind(sid)
            .bind(named.as_ref().map(PersonId::as_str))
            .bind(sub.is_none())
            .fetch_all(&mut *tx)
            .await
            .map_err(unavailable)?;
            ended = named_in_order(&rows)?;
        }
        if ended.is_empty()
            && let Some(person) = &named
        {
            // Nothing matched: fail closed, every open session of the person the `sub` names.
            let open = open_of(&mut tx, person).await?;
            ended = open.into_iter().map(|s| s.name).collect();
        }
        let names: Vec<String> = ended.iter().map(|n| n.as_str().to_owned()).collect();
        end_names(&mut tx, &names, now, EndReason::BackChannel).await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(ended)
    }
}
