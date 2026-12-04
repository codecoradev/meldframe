//! The hourly clean-up (ADR-0022, storage): sessions that ended or ran out of time, login attempts that are no longer live, the `jti` of logout tokens that can no longer be read, and auth events past their retention.
//!
//! Grants are never removed.
//!
//! This is the one place a session limit is written in SQL, because a purge of many rows cannot read each into Rust. It
//! is the negation of `Session::is_live` (`SessionLimits::live` and not ended) and of `attempt_live`, boundary for
//! boundary: `tests/purge.rs` holds both to the Rust rule at every instant around each limit, so the row a lookup would
//! no longer find is the row the purge removes, and no other.

use meldframe_auth::SessionLimits;
use meldframe_identity::{IdentityError, Purged};

use crate::PgIdentity;
use crate::attempts::{LIVE, live_bounds};
use crate::db::{ms, time, unavailable};

/// How long an auth event is kept, in milliseconds: 90 days (ADR-0022, section 8 of the decisions). The trigger of
/// `0009_identity.sql` states the same number.
pub const EVENT_RETENTION_MS: u64 = 90 * 24 * 3_600_000;

/// What one pass of the janitor removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cleaned {
    /// Sessions and login attempts.
    pub purged: Purged,
    /// Logout-token ids that had run out.
    pub jtis: u64,
    /// Auth events older than [`EVENT_RETENTION_MS`].
    pub events: u64,
}

impl PgIdentity {
    pub(crate) async fn purge_async(
        &self,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Purged, IdentityError> {
        let now = time(now_ms)?;
        let (ahead, _, life) = live_bounds(now_ms);
        let mut tx = self.begin().await?;
        // Not (not ended and within both limits and not too far ahead): the negation of `Session::is_live`. The two
        // differences are clamped at zero, as `saturating_sub` is, so a row from the future never reads as old.
        let sessions = sqlx::query(
            "delete from sign_in_sessions where not (ended_at_ms is null and created_ms <= $1 and last_seen_ms <= $1 \
             and greatest($2 - created_ms, 0) < $3 and greatest($2 - last_seen_ms, 0) < $4)",
        )
        .bind(ahead)
        .bind(now)
        .bind(ms(limits.absolute_ms))
        .bind(ms(limits.idle_ms))
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?
        .rows_affected();
        let attempts = sqlx::query(&format!("delete from login_attempts where not {LIVE}"))
            .bind(ahead)
            .bind(now)
            .bind(life)
            .execute(&mut *tx)
            .await
            .map_err(unavailable)?
            .rows_affected();
        tx.commit().await.map_err(unavailable)?;
        Ok(Purged {
            sessions: usize::try_from(sessions).unwrap_or(usize::MAX),
            attempts: usize::try_from(attempts).unwrap_or(usize::MAX),
        })
    }

    pub(crate) async fn remember_jti_async(
        &self,
        issuer: &str,
        jti: &str,
        until_ms: u64,
        now_ms: u64,
    ) -> Result<bool, IdentityError> {
        let now = time(now_ms)?;
        let until = time(until_ms)?;
        // The first taker inserts; a later one finds the row and takes it only when the first has run out, so a token
        // is never accepted twice while it could still be read.
        let taken: Option<bool> = sqlx::query_scalar(
            "insert into backchannel_jti (issuer, jti, until_ms) values ($1, $2, $3) \
             on conflict (issuer, jti) do update set until_ms = excluded.until_ms \
             where backchannel_jti.until_ms <= $4 returning true",
        )
        .bind(issuer)
        .bind(jti)
        .bind(until)
        .bind(now)
        .fetch_optional(self.pool())
        .await
        .map_err(unavailable)?;
        Ok(taken.is_some())
    }

    pub(crate) async fn clean_async(
        &self,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Cleaned, IdentityError> {
        let now = time(now_ms)?;
        let purged = self.purge_async(now_ms, limits).await?;
        let jtis = sqlx::query("delete from backchannel_jti where until_ms <= $1")
            .bind(now)
            .execute(self.pool())
            .await
            .map_err(unavailable)?
            .rows_affected();
        let events = self.purge_events_async(now_ms).await?;
        Ok(Cleaned {
            purged,
            jtis,
            events,
        })
    }

    pub(crate) async fn purge_events_async(&self, now_ms: u64) -> Result<u64, IdentityError> {
        let now = time(now_ms)?;
        // The trigger measures the retention on the database's clock, because it has no argument to take the time
        // from, and refuses a delete of a younger row. The cut is the earlier of the two clocks, so a test clock that is
        // ahead of the database's can never make the statement ask for what the trigger will refuse.
        let done = sqlx::query(
            "delete from auth_events where at_ms < least($1, (extract(epoch from clock_timestamp()) * 1000)::bigint) - $2",
        )
        .bind(now)
        .bind(ms(EVENT_RETENTION_MS))
        .execute(self.pool())
        .await
        .map_err(unavailable)?;
        Ok(done.rows_affected())
    }
}
