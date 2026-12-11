//! The file list in Postgres (ADR-0029): the `files` rows of migrations 0001, 0003 and 0011 read as a listing. A row is made by
//! the first op (`append`) or by a create here; the list needs no table of its own. Counting and inserting take
//! `pg_advisory_xact_lock` on the workspace's files, with a key prefix of its own (`files:`; the other stores use `batches:`,
//! `checkpoints:` and `design_review:`), so two creates at once cannot both take the last place. A delete locks the row,
//! counts what the log held, removes the critique lists (no foreign key) and the row, and the foreign keys of 0001, 0007
//! and 0008 cascade the ops, snapshots, batch headers and checkpoints in the same transaction.

use super::{PgStore, RAW_WORKSPACE, room_key};
use crate::db::{db_i64, from_db_seq};
use files_store::{
    Cursor, FileEntry, FileError, FileIndex, MAX_FILES_PER_WORKSPACE, Page, Removed, Title,
};
use sqlx::{PgConnection, Row, postgres::PgRow};

fn failed(e: sqlx::Error) -> FileError {
    FileError::Unavailable(format!("{e}"))
}

/// A listing row: the name, the title, the counter, the creation time and the time of the last op, in milliseconds. The
/// last op's time is read from that op by its primary key, so a file with a long log costs one lookup.
const ENTRY: &str = "select f.name, f.title, f.seq, \
    floor(extract(epoch from f.created_at) * 1000)::bigint as created_ms, \
    greatest(floor(extract(epoch from coalesce( \
        (select o.created_at from ops o where o.file_id = f.id and o.seq = f.seq), f.created_at)) * 1000)::bigint, \
        floor(extract(epoch from f.created_at) * 1000)::bigint) as updated_ms \
    from files f";

fn entry(r: &PgRow) -> FileEntry {
    FileEntry {
        id: r.get("name"),
        title: r.get("title"),
        seq: from_db_seq(r.get("seq")),
        created_ms: from_db_seq(r.get("created_ms")),
        updated_ms: from_db_seq(r.get("updated_ms")),
    }
}

/// The lock of a workspace's file list, held until the transaction ends.
async fn lock(tx: &mut PgConnection, workspace: &str) -> Result<(), sqlx::Error> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("files:{}:{workspace}", workspace.len()))
        .execute(tx)
        .await
        .map(|_| ())
}

async fn exists(tx: &mut PgConnection, room: &str) -> Result<bool, FileError> {
    sqlx::query_scalar("select exists (select 1 from files where id = $1)")
        .bind(room)
        .fetch_one(tx)
        .await
        .map_err(failed)
}

/// Make the row of a file in a workspace that has room, under the workspace's lock. The caller has checked it is not there.
async fn insert(
    tx: &mut PgConnection,
    (workspace, file): (&str, &str),
    title: Option<&Title>,
    at_ms: u64,
) -> Result<(), FileError> {
    let held: i64 = sqlx::query_scalar("select count(*) from files where workspace_id = $1")
        .bind(workspace)
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
    if usize::try_from(held).unwrap_or(usize::MAX) >= MAX_FILES_PER_WORKSPACE {
        return Err(FileError::Full);
    }
    sqlx::query(
        "insert into files (id, schema_version, workspace_id, name, title, created_at) \
         values ($1, $2, $3, $4, $5, 'epoch'::timestamptz + ($6::bigint * interval '1 millisecond'))",
    )
    .bind(room_key(workspace, file))
    .bind(meldframe_protocol::SCHEMA_VERSION as i32)
    .bind(workspace)
    .bind(file)
    .bind(title.map(Title::as_str))
    .bind(db_i64(at_ms))
    .execute(tx)
    .await
    .map_err(failed)?;
    Ok(())
}

async fn read(tx: &mut PgConnection, room: &str) -> Result<Option<FileEntry>, FileError> {
    let sql = format!("{ENTRY} where f.id = $1");
    let row = sqlx::query(&sql)
        .bind(room)
        .fetch_optional(tx)
        .await
        .map_err(failed)?;
    Ok(row.as_ref().map(entry))
}

impl PgStore {
    /// Run `f` in a transaction on the runtime of the store, committing when it returns `Ok`. Blocks, like the other
    /// `PgStore` methods: call it off the async runtime.
    fn file_tx<T>(
        &self,
        f: impl AsyncFnOnce(&mut PgConnection) -> Result<T, FileError>,
    ) -> Result<T, FileError> {
        self.block_on(async {
            let mut tx = self.pool.begin().await.map_err(failed)?;
            let out = f(&mut *tx).await?;
            tx.commit().await.map_err(failed)?;
            Ok(out)
        })
    }
}

impl FileIndex for PgStore {
    fn list(
        &self,
        workspace: &str,
        limit: usize,
        after: Option<&Cursor>,
    ) -> Result<Page, FileError> {
        let sql = format!(
            "select * from ({ENTRY} where f.workspace_id = $1) l \
             where $2::bigint is null or l.created_ms < $2 or (l.created_ms = $2 and l.name collate \"C\" < $3::text) \
             order by l.created_ms desc, l.name collate \"C\" desc limit $4"
        );
        let rows = self
            .block_on(
                sqlx::query(&sql)
                    .bind(workspace)
                    .bind(after.map(|c| db_i64(c.created_ms)))
                    .bind(after.map(|c| c.id.as_str()))
                    .bind(db_i64(limit as u64).saturating_add(1))
                    .fetch_all(&self.pool),
            )
            .map_err(failed)?;
        let mut items: Vec<FileEntry> = rows.iter().map(entry).collect();
        let more = items.len() > limit;
        items.truncate(limit);
        let next = items.last().filter(|_| more).map(|e| Cursor {
            created_ms: e.created_ms,
            id: e.id.clone(),
        });
        Ok(Page { items, next })
    }

    fn get(&self, workspace: &str, file: &str) -> Result<Option<FileEntry>, FileError> {
        let room = room_key(workspace, file);
        self.block_on(async {
            let mut conn = self.pool.acquire().await.map_err(failed)?;
            read(&mut conn, &room).await
        })
    }

    fn create(
        &self,
        workspace: &str,
        file: &str,
        title: Option<&Title>,
        at_ms: u64,
    ) -> Result<FileEntry, FileError> {
        let room = room_key(workspace, file);
        self.file_tx(async |tx| {
            lock(tx, workspace).await.map_err(failed)?;
            if exists(tx, &room).await? {
                return Err(FileError::Exists);
            }
            insert(tx, (workspace, file), title, at_ms).await?;
            read(tx, &room)
                .await?
                .ok_or_else(|| FileError::Unavailable("the row is gone".into()))
        })
    }

    fn admits(&self, workspace: &str, file: &str) -> Result<(), FileError> {
        let room = room_key(workspace, file);
        self.block_on(async {
            let held: i64 = sqlx::query_scalar(
                "select case when exists (select 1 from files where id = $2) then -1 \
                 else (select count(*) from files where workspace_id = $1) end",
            )
            .bind(workspace)
            .bind(&room)
            .fetch_one(&self.pool)
            .await
            .map_err(failed)?;
            if held >= 0 && usize::try_from(held).unwrap_or(usize::MAX) >= MAX_FILES_PER_WORKSPACE {
                return Err(FileError::Full);
            }
            Ok(())
        })
    }

    fn rename(
        &self,
        workspace: &str,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileError> {
        let room = room_key(workspace, file);
        self.file_tx(async |tx| {
            let done = sqlx::query("update files set title = $2 where id = $1")
                .bind(&room)
                .bind(title.map(Title::as_str))
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
            if done.rows_affected() == 0 {
                return Err(FileError::NotFound);
            }
            read(tx, &room).await?.ok_or(FileError::NotFound)
        })
    }

    fn delete(&self, workspace: &str, file: &str) -> Result<Removed, FileError> {
        let room = room_key(workspace, file);
        // `RAW_WORKSPACE` files (a key outside the key form) are not a workspace's: the server never names them.
        debug_assert_ne!(workspace, RAW_WORKSPACE);
        self.file_tx(async |tx| {
            // The row lock orders this against an append, which takes it too.
            let held = sqlx::query_scalar::<_, i64>("select seq from files where id = $1 for update")
                .bind(&room)
                .fetch_optional(&mut *tx)
                .await
                .map_err(failed)?;
            if held.is_none() {
                return Err(FileError::NotFound);
            }
            let row = sqlx::query(
                "select count(*) as ops, coalesce(sum(bytes), 0)::bigint as bytes from ops where file_id = $1",
            )
            .bind(&room)
            .fetch_one(&mut *tx)
            .await
            .map_err(failed)?;
            sqlx::query("delete from design_review_items where workspace_id = $1 and file = $2")
                .bind(workspace)
                .bind(file)
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
            sqlx::query("delete from files where id = $1")
                .bind(&room)
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
            Ok(Removed {
                ops: from_db_seq(row.get("ops")),
                bytes: from_db_seq(row.get("bytes")),
            })
        })
    }
}
