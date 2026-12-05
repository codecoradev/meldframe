//! Login attempts: begin under the cap of live ones, and read once.
//!
//! The live ones are counted and the new one inserted under one lock (`identity-attempts`), so two logins that begin at
//! once cannot pass 1,000. Reading an attempt is one `delete ... returning`: two callbacks of one attempt cannot both
//! get it, whatever the timing, because the second statement finds no row.

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    ATTEMPT_LIFE_MS, AttemptName, IdentityError, LoginAttempt, MAX_LIVE_ATTEMPTS, NewLoginAttempt,
    ReturnTo,
};
use sqlx::Row;

use crate::PgIdentity;
use crate::db::{from_ms, is_taken, lock, ms, time, unavailable};

/// The SQL of `attempt_live`: made at most the leeway ahead of the clock, and less than the life old. `$1` is the time
/// the leeway is added to, already clamped, `$2` the time of the call and `$3` the life; the purge of `janitor.rs` negates
/// it, and a test holds both to `meldframe_identity::attempt_live` at every boundary instant.
pub(crate) const LIVE: &str = "(created_ms <= $1 and $2 - created_ms < $3)";

/// The bounds of [`LIVE`] for a call at `now_ms`: the clamped time ahead, the time itself and the life.
pub(crate) fn live_bounds(now_ms: u64) -> (i64, i64, i64) {
    (
        ms(now_ms.saturating_add(SessionLimits::SKEW_MS)),
        ms(now_ms),
        ms(ATTEMPT_LIFE_MS),
    )
}

impl PgIdentity {
    pub(crate) async fn begin_login_async(
        &self,
        name: &AttemptName,
        attempt: NewLoginAttempt,
        now_ms: u64,
    ) -> Result<(), IdentityError> {
        time(now_ms)?;
        let row = attempt.begun(now_ms);
        let mut tx = self.begin().await?;
        lock(&mut tx, "identity-attempts").await?;
        let taken: bool =
            sqlx::query_scalar("select exists (select 1 from login_attempts where name_hash = $1)")
                .bind(name.as_str())
                .fetch_one(&mut *tx)
                .await
                .map_err(unavailable)?;
        if taken {
            return Err(IdentityError::IdTaken);
        }
        let (ahead, now, life) = live_bounds(now_ms);
        let live: i64 =
            sqlx::query_scalar(&format!("select count(*) from login_attempts where {LIVE}"))
                .bind(ahead)
                .bind(now)
                .bind(life)
                .fetch_one(&mut *tx)
                .await
                .map_err(unavailable)?;
        if usize::try_from(live).unwrap_or(usize::MAX) >= MAX_LIVE_ATTEMPTS {
            return Err(IdentityError::AttemptsFull);
        }
        let made = sqlx::query(
            "insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms) values ($1, $2, $3, $4, $5, $6)",
        )
        .bind(name.as_str())
        .bind(row.state())
        .bind(row.nonce())
        .bind(row.verifier())
        .bind(row.return_to().as_str())
        .bind(ms(row.created_ms()))
        .execute(&mut *tx)
        .await;
        match made {
            Ok(_) => {}
            Err(e) if is_taken(&e) => return Err(IdentityError::IdTaken),
            Err(e) => return Err(unavailable(e)),
        }
        tx.commit().await.map_err(unavailable)
    }

    pub(crate) async fn take_login_async(
        &self,
        name: &AttemptName,
    ) -> Result<Option<LoginAttempt>, IdentityError> {
        let row = sqlx::query(
            "delete from login_attempts where name_hash = $1 returning state, nonce, verifier, return_to, created_ms",
        )
        .bind(name.as_str())
        .fetch_optional(self.pool())
        .await
        .map_err(unavailable)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let text = |column: &str| row.try_get::<String, _>(column).map_err(unavailable);
        // The secrets were checked when the attempt began; a row that no longer passes the same check is not ours.
        let new = NewLoginAttempt::new(
            &text("state")?,
            &text("nonce")?,
            &text("verifier")?,
            ReturnTo::from_query(&text("return_to")?),
        )
        .map_err(|_| IdentityError::Unavailable)?;
        Ok(Some(new.begun(from_ms(row.get::<i64, _>("created_ms")))))
    }
}
