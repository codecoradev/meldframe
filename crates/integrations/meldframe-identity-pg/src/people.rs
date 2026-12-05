//! People, workspaces, memberships and the allow-list, and the first sign-in that makes the three rows together.
//!
//! The people of a database are counted and a new one inserted under one lock (`identity-people`), so the cap of an open
//! sign-up holds when two first sign-ins run at once; the loser of two for one subject finds the person the winner made
//! and returns it with `created: false`, never `IdTaken` and never `Unavailable`.

use meldframe_identity::{
    DisabledPerson, EndReason, IdentityError, Membership, Person, PersonId, SignIn, SignedIn,
    Subject, Workspace, WorkspaceId, admit,
};
use sqlx::PgConnection;

use crate::PgIdentity;
use crate::db::{Tx, is_taken, lock, person_lock, time, unavailable};
use crate::lookups::{person_by_subject, personal_workspace};
use crate::rows::{PERSON_COLS, membership_of, person_of, workspace_of};

/// The person of a sign-in, when there is one: found, or refused when disabled.
async fn existing(
    conn: &mut PgConnection,
    subject: &Subject,
) -> Result<Option<SignedIn>, IdentityError> {
    let Some(person) = person_by_subject(conn, subject).await? else {
        return Ok(None);
    };
    if person.is_disabled() {
        return Err(IdentityError::Disabled);
    }
    let workspace = personal_workspace(conn, &person.id).await?;
    Ok(Some(SignedIn {
        person,
        workspace,
        created: false,
    }))
}

impl PgIdentity {
    pub(crate) async fn allow_subject_async(&self, subject: &Subject) -> Result<(), IdentityError> {
        sqlx::query(
            "insert into allowed_subjects (issuer, subject) values ($1, $2) on conflict do nothing",
        )
        .bind(subject.issuer())
        .bind(subject.subject())
        .execute(self.pool())
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    pub(crate) async fn is_allowed_async(&self, subject: &Subject) -> Result<bool, IdentityError> {
        sqlx::query_scalar(
            "select exists (select 1 from allowed_subjects where issuer = $1 and subject = $2)",
        )
        .bind(subject.issuer())
        .bind(subject.subject())
        .fetch_one(self.pool())
        .await
        .map_err(unavailable)
    }

    pub(crate) async fn sign_in_async(&self, claim: SignIn) -> Result<SignedIn, IdentityError> {
        let mut tx = self.begin().await?;
        if let Some(found) = existing(&mut tx, claim.subject()).await? {
            return Ok(found);
        }
        // A new person: count and insert under one lock, and look again, for the winner of two may have made them.
        lock(&mut tx, "identity-people").await?;
        if let Some(found) = existing(&mut tx, claim.subject()).await? {
            return Ok(found);
        }
        let listed: bool = sqlx::query_scalar(
            "select exists (select 1 from allowed_subjects where issuer = $1 and subject = $2)",
        )
        .bind(claim.subject().issuer())
        .bind(claim.subject().subject())
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        let people: i64 = sqlx::query_scalar("select count(*) from people")
            .fetch_one(&mut *tx)
            .await
            .map_err(unavailable)?;
        admit(
            claim.policy(),
            listed,
            usize::try_from(people).unwrap_or(usize::MAX),
        )?;
        let taken: bool = sqlx::query_scalar(
            "select exists (select 1 from people where id = $1) or exists (select 1 from workspaces where id = $2)",
        )
        .bind(claim.ids().person.as_str())
        .bind(claim.ids().workspace.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        if taken {
            return Err(IdentityError::IdTaken);
        }
        let (person, workspace, membership) = claim.into_rows();
        write_first_rows(&mut tx, &person, &workspace, &membership).await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(SignedIn {
            workspace: workspace.id,
            person,
            created: true,
        })
    }

    pub(crate) async fn person_async(
        &self,
        id: &PersonId,
    ) -> Result<Option<Person>, IdentityError> {
        let row = sqlx::query(&format!("select {PERSON_COLS} from people where id = $1"))
            .bind(id.as_str())
            .fetch_optional(self.pool())
            .await
            .map_err(unavailable)?;
        row.as_ref().map(person_of).transpose()
    }

    pub(crate) async fn person_by_subject_async(
        &self,
        subject: &Subject,
    ) -> Result<Option<Person>, IdentityError> {
        let mut conn = self.pool().acquire().await.map_err(unavailable)?;
        person_by_subject(&mut conn, subject).await
    }

    pub(crate) async fn workspace_async(
        &self,
        id: &WorkspaceId,
    ) -> Result<Option<Workspace>, IdentityError> {
        let row = sqlx::query("select id, name, owner_id from workspaces where id = $1")
            .bind(id.as_str())
            .fetch_optional(self.pool())
            .await
            .map_err(unavailable)?;
        row.as_ref().map(workspace_of).transpose()
    }

    pub(crate) async fn memberships_of_async(
        &self,
        person: &PersonId,
    ) -> Result<Vec<Membership>, IdentityError> {
        let rows = sqlx::query(
            "select workspace_id, person_id, role from memberships where person_id = $1 order by seq",
        )
        .bind(person.as_str())
        .fetch_all(self.pool())
        .await
        .map_err(unavailable)?;
        rows.iter().map(membership_of).collect()
    }

    pub(crate) async fn disable_async(
        &self,
        person: &PersonId,
        now_ms: u64,
    ) -> Result<DisabledPerson, IdentityError> {
        let now = time(now_ms)?;
        let mut tx = self.begin().await?;
        lock(&mut tx, &person_lock(person.as_str())).await?;
        // The first time stays: a second call keeps it and ends nothing more.
        let found = sqlx::query(
            "update people set disabled_at_ms = coalesce(disabled_at_ms, $2) where id = $1 returning id",
        )
        .bind(person.as_str())
        .bind(now)
        .fetch_optional(&mut *tx)
        .await
        .map_err(unavailable)?;
        if found.is_none() {
            return Err(IdentityError::UnknownPerson);
        }
        let sessions =
            crate::sessions::end_open(&mut tx, person, now, EndReason::PersonDisabled).await?;
        let grants = crate::grants::revoke_all_live(&mut tx, person, now).await?;
        tx.commit().await.map_err(unavailable)?;
        Ok(DisabledPerson { sessions, grants })
    }
}

/// The three rows of a first sign-in, in the order the keys need them.
async fn write_first_rows(
    tx: &mut Tx<'_>,
    person: &Person,
    workspace: &Workspace,
    membership: &Membership,
) -> Result<(), IdentityError> {
    let made = async {
        sqlx::query(
            "insert into people (id, issuer, subject, display_name) values ($1, $2, $3, $4)",
        )
        .bind(person.id.as_str())
        .bind(person.subject.issuer())
        .bind(person.subject.subject())
        .bind(&person.display_name)
        .execute(&mut **tx)
        .await?;
        sqlx::query("insert into workspaces (id, name, owner_id) values ($1, $2, $3)")
            .bind(workspace.id.as_str())
            .bind(&workspace.name)
            .bind(workspace.owner.as_str())
            .execute(&mut **tx)
            .await?;
        sqlx::query(
            "insert into memberships (workspace_id, person_id, role) values ($1, $2, 'owner')",
        )
        .bind(membership.workspace.as_str())
        .bind(membership.person.as_str())
        .execute(&mut **tx)
        .await
    }
    .await;
    match made {
        Ok(_) => Ok(()),
        // Under the lock this cannot be a race, so a key that is taken is an id that was: the caller makes new ones.
        Err(e) if is_taken(&e) => Err(IdentityError::IdTaken),
        Err(e) => Err(unavailable(e)),
    }
}
