//! The queue of calls to the identity provider's revoke: which are due, what the provider answered, and the person's retry.
//!
//! The rules (the backoff, the day after which a call gives up) are `meldframe_identity::next_retry`; this file reads
//! the rows and writes what it says.
//!
//! An answer and an act of the person can arrive for one grant at once (a worker's call finishes while the person allows
//! the client again), so both take the lock of the grant's person: whichever runs second finds the call already
//! cancelled or answered and leaves it as it is.

use meldframe_identity::{
    Grant, GrantId, GrantState, IdentityError, IdpRevoke, PersonId, RevokeAnswer, RevokeJob,
    Subject, next_retry,
};
use sqlx::Row;

use crate::PgIdentity;
use crate::db::{lock, ms, person_lock, time, unavailable};
use crate::grants::owned;
use crate::rows::{GRANT_COLS, grant_id, grant_of};

impl PgIdentity {
    pub(crate) async fn due_revokes_async(
        &self,
        now_ms: u64,
        limit: usize,
    ) -> Result<Vec<RevokeJob>, IdentityError> {
        let now = time(now_ms)?;
        let rows = sqlx::query(
            "select g.id, g.client_id, g.attempts, g.next_attempt_ms, p.issuer, p.subject \
             from agent_grants g join people p on p.id = g.person_id \
             where g.state = 'revoked' and g.idp_revoke = 'queued' and g.next_attempt_ms <= $1 \
             order by g.next_attempt_ms, g.seq limit $2",
        )
        .bind(now)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(self.pool())
        .await
        .map_err(unavailable)?;
        let mut jobs = Vec::with_capacity(rows.len());
        for row in &rows {
            let bad = |_| IdentityError::Unavailable;
            jobs.push(RevokeJob {
                grant: grant_id(row, "id")?,
                subject: Subject::new(
                    &row.try_get::<String, _>("issuer").map_err(bad)?,
                    &row.try_get::<String, _>("subject").map_err(bad)?,
                )
                .map_err(|_| IdentityError::Unavailable)?,
                client: meldframe_identity::ClientId::new(
                    &row.try_get::<String, _>("client_id").map_err(bad)?,
                )
                .map_err(|_| IdentityError::Unavailable)?,
                attempts: u32::try_from(row.try_get::<i32, _>("attempts").map_err(bad)?)
                    .unwrap_or(0),
                due_ms: u64::try_from(row.try_get::<i64, _>("next_attempt_ms").map_err(bad)?)
                    .unwrap_or(0),
            });
        }
        Ok(jobs)
    }

    pub(crate) async fn record_revoke_async(
        &self,
        id: &GrantId,
        answer: RevokeAnswer,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        time(now_ms)?;
        let mut tx = self.begin().await?;
        let person: Option<String> =
            sqlx::query_scalar("select person_id from agent_grants where id = $1")
                .bind(id.as_str())
                .fetch_optional(&mut *tx)
                .await
                .map_err(unavailable)?;
        let Some(person) = person else {
            return Err(IdentityError::UnknownGrant);
        };
        lock(&mut tx, &person_lock(&person)).await?;
        // Read the grant again under the lock: the person may have allowed the client again a moment ago.
        let row = sqlx::query(&format!(
            "select {GRANT_COLS} from agent_grants where id = $1 for update"
        ))
        .bind(id.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        let grant = grant_of(&row)?;
        if grant.state != GrantState::Revoked || grant.idp_revoke != IdpRevoke::Queued {
            return Ok(grant);
        }
        let attempts = grant.attempts.saturating_add(1);
        let revoked = grant.revoked_ms.unwrap_or(now_ms);
        let row = match answer {
            RevokeAnswer::Confirmed => {
                // Never before the revoke it confirms: a clock that went back must not make the bound smaller.
                sqlx::query(&format!(
                    "update agent_grants set attempts = $2, idp_revoke = 'confirmed', confirmed_ms = $3, next_attempt_ms = null \
                     where id = $1 returning {GRANT_COLS}"
                ))
                .bind(id.as_str())
                .bind(i32::try_from(attempts).unwrap_or(i32::MAX))
                .bind(ms(now_ms.max(revoked)))
                .fetch_one(&mut *tx)
                .await
            }
            RevokeAnswer::NotConfirmed => {
                let next = next_retry(revoked, attempts, now_ms);
                sqlx::query(&format!(
                    "update agent_grants set attempts = $2, idp_revoke = $3, next_attempt_ms = $4 \
                     where id = $1 returning {GRANT_COLS}"
                ))
                .bind(id.as_str())
                .bind(i32::try_from(attempts).unwrap_or(i32::MAX))
                .bind(if next.is_some() { IdpRevoke::Queued } else { IdpRevoke::Failed }.as_str())
                .bind(next.map(ms))
                .fetch_one(&mut *tx)
                .await
            }
        }
        .map_err(unavailable)?;
        let grant = grant_of(&row)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(grant)
    }

    pub(crate) async fn retry_revoke_async(
        &self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        let now = time(now_ms)?;
        let mut tx = self.begin().await?;
        lock(&mut tx, &person_lock(person.as_str())).await?;
        let grant = owned(&mut tx, person, id).await?;
        if grant.state != GrantState::Revoked {
            return Err(IdentityError::WrongState(grant.state));
        }
        if !matches!(grant.idp_revoke, IdpRevoke::Queued | IdpRevoke::Failed) {
            return Err(IdentityError::NotRetryable(grant.idp_revoke));
        }
        let row = sqlx::query(&format!(
            "update agent_grants set idp_revoke = 'queued', attempts = 0, next_attempt_ms = $2 where id = $1 returning {GRANT_COLS}"
        ))
        .bind(id.as_str())
        .bind(now)
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        let grant = grant_of(&row)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(grant)
    }
}
