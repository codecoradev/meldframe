//! Agent grants: the token judged against the rows of its pair, and the acts of the person (approve, deny, revoke, allow again).
//!
//! The decisions are `meldframe_identity::grant_rules`' (`judge`, `approval_bound`, `allow_again_bound`, `slot_free`);
//! this file reads the rows, asks, and writes, so the memory adapter and this one cannot read the ADR differently. The
//! queue of calls to the identity provider is in `revokes.rs`.
//!
//! Every write takes the lock of the person first, and the lock of the workspace after it when it adds a live grant, in
//! that order and no other, so the caps of 20 and 100 hold when calls run at once and no two calls wait for each other
//! in a circle. Time comes from the `now_ms` of the call and from no clock of the database.

use meldframe_identity::{
    Admission, ClientHash, Grant, GrantId, GrantState, GrantTicket, IdentityError, PersonId,
    RevokeReason, TierCap, TokenClaim, Verdict, WorkspaceId, allow_again_bound, approval_bound,
    judge, last_used_due, slot_free,
};
use sqlx::{PgConnection, Row};

use crate::PgIdentity;
use crate::db::{Tx, is_taken, lock, ms, person_lock, time, unavailable};
use crate::lookups::{enabled, person_by_subject, personal_workspace};
use crate::rows::{GRANT_COLS, grant_id, grant_of};

/// The rows of one (person, client) pair, oldest first.
pub(crate) async fn pair_of(
    conn: &mut PgConnection,
    person: &PersonId,
    client: &ClientHash,
) -> Result<Vec<Grant>, IdentityError> {
    let rows = sqlx::query(&format!(
        "select {GRANT_COLS} from agent_grants where person_id = $1 and client_hash = $2 order by seq"
    ))
    .bind(person.as_str())
    .bind(client.as_str())
    .fetch_all(conn)
    .await
    .map_err(unavailable)?;
    rows.iter().map(grant_of).collect()
}

/// How many grants the person and the workspace hold that are pending or active.
async fn live_counts(
    conn: &mut PgConnection,
    person: &PersonId,
    workspace: &WorkspaceId,
) -> Result<(usize, usize), IdentityError> {
    let row = sqlx::query(
        "select count(*) filter (where person_id = $1) as of_person, count(*) as of_workspace \
         from agent_grants where workspace_id = $2 and state in ('pending', 'active')",
    )
    .bind(person.as_str())
    .bind(workspace.as_str())
    .fetch_one(conn)
    .await
    .map_err(unavailable)?;
    let n = |column: &str| usize::try_from(row.get::<i64, _>(column)).unwrap_or(usize::MAX);
    Ok((n("of_person"), n("of_workspace")))
}

/// A grant that belongs to `person`; any other is unknown, so a person cannot tell another's from a grant that is not
/// there.
pub(crate) async fn owned(
    conn: &mut PgConnection,
    person: &PersonId,
    id: &GrantId,
) -> Result<Grant, IdentityError> {
    let row = sqlx::query(&format!(
        "select {GRANT_COLS} from agent_grants where id = $1 and person_id = $2"
    ))
    .bind(id.as_str())
    .bind(person.as_str())
    .fetch_optional(conn)
    .await
    .map_err(unavailable)?;
    match row {
        Some(row) => grant_of(&row),
        None => Err(IdentityError::UnknownGrant),
    }
}

/// Whether a grant with this id exists, whoever's it is.
async fn id_exists(conn: &mut PgConnection, id: &GrantId) -> Result<bool, IdentityError> {
    sqlx::query_scalar("select exists (select 1 from agent_grants where id = $1)")
        .bind(id.as_str())
        .fetch_one(conn)
        .await
        .map_err(unavailable)
}

/// Insert a grant that was just made: pending, or active when the person made it by allowing the client again.
async fn insert(tx: &mut Tx<'_>, grant: &Grant) -> Result<(), IdentityError> {
    let made = sqlx::query(
        "insert into agent_grants (id, person_id, workspace_id, client_id, client_hash, label, state, cap, created_ms, not_before_ms) \
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(grant.id.as_str())
    .bind(grant.person.as_str())
    .bind(grant.workspace.as_str())
    .bind(grant.client.as_str())
    .bind(grant.client_hash().as_str())
    .bind(&grant.label)
    .bind(grant.state.as_str())
    .bind(grant.cap.to_stored())
    .bind(ms(grant.created_ms))
    .bind(grant.not_before_ms.map(ms))
    .execute(&mut **tx)
    .await;
    match made {
        Ok(_) => Ok(()),
        Err(e) if is_taken(&e) => Err(IdentityError::IdTaken),
        Err(e) => Err(unavailable(e)),
    }
}

/// Revoke every live grant of a person, for a person who was disabled: an approved one queues the call to the provider,
/// due at once, a pending one owes none. The ids of those that were live, oldest first.
pub(crate) async fn revoke_all_live(
    tx: &mut Tx<'_>,
    person: &PersonId,
    now: i64,
) -> Result<Vec<GrantId>, IdentityError> {
    let rows = sqlx::query(
        "update agent_grants set state = 'revoked', revoked_ms = $2, revoke_reason = $3, \
           idp_revoke = case when state = 'active' then 'queued' else idp_revoke end, \
           attempts = case when state = 'active' then 0 else attempts end, \
           next_attempt_ms = case when state = 'active' then $2 else next_attempt_ms end \
         where person_id = $1 and state in ('pending', 'active') returning id, seq",
    )
    .bind(person.as_str())
    .bind(now)
    .bind(RevokeReason::PersonDisabled.as_str())
    .fetch_all(&mut **tx)
    .await
    .map_err(unavailable)?;
    let mut keyed = Vec::with_capacity(rows.len());
    for row in &rows {
        keyed.push((row.get::<i64, _>("seq"), grant_id(row, "id")?));
    }
    keyed.sort_by_key(|(seq, _)| *seq);
    Ok(keyed.into_iter().map(|(_, id)| id).collect())
}

impl PgIdentity {
    pub(crate) async fn admit_async(
        &self,
        claim: &TokenClaim,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Admission, IdentityError> {
        time(now_ms)?;
        time(claim.iat_ms)?;
        let mut tx = self.begin().await?;
        let Some(found) = person_by_subject(&mut tx, &claim.subject).await? else {
            return Ok(Admission::RequiresSignIn);
        };
        lock(&mut tx, &person_lock(found.id.as_str())).await?;
        // Look at the person again, now that no one can disable them while this call decides.
        let Some(person) = person_by_subject(&mut tx, &claim.subject).await? else {
            return Ok(Admission::RequiresSignIn);
        };
        if person.is_disabled() {
            return Ok(Admission::Disabled);
        }
        let pair = pair_of(&mut tx, &person.id, &claim.client.hash()).await?;
        match judge(&pair, claim.iat_ms) {
            Verdict::Refused(g) => Ok(Admission::Revoked(g.clone())),
            Verdict::Pending(g) => Ok(Admission::Pending {
                grant: g.clone(),
                created: false,
            }),
            Verdict::Active(g) => {
                if !last_used_due(g.last_used_ms, now_ms) {
                    return Ok(Admission::Active(g.clone()));
                }
                let row = sqlx::query(&format!(
                    "update agent_grants set last_used_ms = $2 where id = $1 returning {GRANT_COLS}"
                ))
                .bind(g.id.as_str())
                .bind(ms(now_ms))
                .fetch_one(&mut *tx)
                .await
                .map_err(unavailable)?;
                let grant = grant_of(&row)?;
                tx.commit().await.map_err(unavailable)?;
                Ok(Admission::Active(grant))
            }
            Verdict::New { not_before_ms } => {
                let workspace = personal_workspace(&mut tx, &person.id).await?;
                lock(
                    &mut tx,
                    &format!("identity-workspace:{}", workspace.as_str()),
                )
                .await?;
                let (of_person, of_workspace) =
                    live_counts(&mut tx, &person.id, &workspace).await?;
                if !slot_free(of_person, of_workspace) {
                    return Ok(Admission::Limit);
                }
                if id_exists(&mut tx, &ticket.id).await? {
                    return Err(IdentityError::IdTaken);
                }
                let grant = Grant::new_pending(
                    ticket,
                    &claim.client,
                    &person.id,
                    workspace,
                    not_before_ms,
                    now_ms,
                );
                insert(&mut tx, &grant).await?;
                tx.commit().await.map_err(unavailable)?;
                Ok(Admission::Pending {
                    grant,
                    created: true,
                })
            }
        }
    }

    pub(crate) async fn grant_async(&self, id: &GrantId) -> Result<Option<Grant>, IdentityError> {
        let row = sqlx::query(&format!(
            "select {GRANT_COLS} from agent_grants where id = $1"
        ))
        .bind(id.as_str())
        .fetch_optional(self.pool())
        .await
        .map_err(unavailable)?;
        row.as_ref().map(grant_of).transpose()
    }

    pub(crate) async fn grants_of_async(
        &self,
        person: &PersonId,
    ) -> Result<Vec<Grant>, IdentityError> {
        let rows = sqlx::query(&format!(
            "select {GRANT_COLS} from agent_grants where person_id = $1 order by seq"
        ))
        .bind(person.as_str())
        .fetch_all(self.pool())
        .await
        .map_err(unavailable)?;
        rows.iter().map(grant_of).collect()
    }

    pub(crate) async fn approve_async(
        &self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        time(now_ms)?;
        let mut tx = self.begin().await?;
        lock(&mut tx, &person_lock(person.as_str())).await?;
        let grant = owned(&mut tx, person, id).await?;
        enabled(&mut tx, person).await?;
        if grant.state != GrantState::Pending {
            return Err(IdentityError::WrongState(grant.state));
        }
        let pair = pair_of(&mut tx, person, &grant.client_hash()).await?;
        let bound = approval_bound(&pair, id, now_ms);
        let row = sqlx::query(&format!(
            "update agent_grants set state = 'active', cap = $2, not_before_ms = $3 where id = $1 returning {GRANT_COLS}"
        ))
        .bind(id.as_str())
        .bind(cap.to_stored())
        .bind(bound.map(ms))
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        let grant = grant_of(&row)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(grant)
    }

    pub(crate) async fn deny_async(
        &self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        let now = time(now_ms)?;
        let mut tx = self.begin().await?;
        lock(&mut tx, &person_lock(person.as_str())).await?;
        let grant = owned(&mut tx, person, id).await?;
        if grant.state != GrantState::Pending {
            return Err(IdentityError::WrongState(grant.state));
        }
        let row = sqlx::query(&format!(
            "update agent_grants set state = 'revoked', revoked_ms = $2, revoke_reason = $3 where id = $1 returning {GRANT_COLS}"
        ))
        .bind(id.as_str())
        .bind(now)
        .bind(RevokeReason::Denied.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        let grant = grant_of(&row)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(grant)
    }

    pub(crate) async fn revoke_async(
        &self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        let now = time(now_ms)?;
        let mut tx = self.begin().await?;
        lock(&mut tx, &person_lock(person.as_str())).await?;
        let grant = owned(&mut tx, person, id).await?;
        match grant.state {
            GrantState::Pending => return Err(IdentityError::WrongState(GrantState::Pending)),
            // Revoking a grant that is revoked already changes nothing.
            GrantState::Revoked => return Ok(grant),
            GrantState::Active => {}
        }
        let row = sqlx::query(&format!(
            "update agent_grants set state = 'revoked', revoked_ms = $2, revoke_reason = $3, \
               idp_revoke = 'queued', attempts = 0, next_attempt_ms = $2 where id = $1 returning {GRANT_COLS}"
        ))
        .bind(id.as_str())
        .bind(now)
        .bind(RevokeReason::Revoked.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        let grant = grant_of(&row)?;
        tx.commit().await.map_err(unavailable)?;
        Ok(grant)
    }

    pub(crate) async fn allow_again_async(
        &self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        time(now_ms)?;
        let mut tx = self.begin().await?;
        lock(&mut tx, &person_lock(person.as_str())).await?;
        let old = owned(&mut tx, person, id).await?;
        enabled(&mut tx, person).await?;
        if old.state != GrantState::Revoked {
            return Err(IdentityError::WrongState(old.state));
        }
        let pair = pair_of(&mut tx, person, &old.client_hash()).await?;
        let bound = allow_again_bound(&pair, now_ms);
        let live = pair.iter().find(|g| g.state.is_live()).cloned();
        // Everything that can refuse is asked before anything is written.
        match &live {
            Some(g) if g.state == GrantState::Active => {
                return Err(IdentityError::WrongState(GrantState::Active));
            }
            Some(_) => {}
            None => {
                lock(
                    &mut tx,
                    &format!("identity-workspace:{}", old.workspace.as_str()),
                )
                .await?;
                let (of_person, of_workspace) =
                    live_counts(&mut tx, person, &old.workspace).await?;
                if !slot_free(of_person, of_workspace) {
                    return Err(IdentityError::GrantLimit);
                }
                if id_exists(&mut tx, &ticket.id).await? {
                    return Err(IdentityError::IdTaken);
                }
            }
        }
        // A call to the provider still owed for the pair would revoke the refresh tokens of the grant allowed now.
        sqlx::query(
            "update agent_grants set idp_revoke = 'cancelled', next_attempt_ms = null \
             where person_id = $1 and client_hash = $2 and idp_revoke in ('queued', 'failed')",
        )
        .bind(person.as_str())
        .bind(old.client_hash().as_str())
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
        let grant = match live {
            Some(pending) => {
                let row = sqlx::query(&format!(
                    "update agent_grants set state = 'active', cap = $2, not_before_ms = $3 where id = $1 returning {GRANT_COLS}"
                ))
                .bind(pending.id.as_str())
                .bind(cap.to_stored())
                .bind(ms(bound))
                .fetch_one(&mut *tx)
                .await
                .map_err(unavailable)?;
                grant_of(&row)?
            }
            None => {
                let mut grant = Grant::new_pending(
                    ticket,
                    &old.client,
                    person,
                    old.workspace.clone(),
                    Some(bound),
                    now_ms,
                );
                grant.state = GrantState::Active;
                grant.cap = cap;
                if ticket.name.is_none() {
                    grant.label = old.label;
                }
                insert(&mut tx, &grant).await?;
                grant
            }
        };
        tx.commit().await.map_err(unavailable)?;
        Ok(grant)
    }
}
