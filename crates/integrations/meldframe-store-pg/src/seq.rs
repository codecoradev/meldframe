//! The numbering of a room in Postgres (ADR-0029): its head, and the floor below which its current or next generation has no
//! ops. A file that is deleted and made again must not repeat a number of the file that went, so `files.seq` of the new row
//! starts above the old head (the triggers of `migrations/0011_file_title.sql` keep the floor in `file_seq_floors`).

use super::{PgStore, db_err};
use crate::db::from_db_seq;
use meldframe_host::StoreError;

impl PgStore {
    /// The number of the room's last op; for a name with no row, the floor a file of that name starts from (0 for a name
    /// that never held ops): the number the next op follows.
    pub(crate) fn head_of(&self, room: &str) -> Result<u64, StoreError> {
        let seq: i64 = self
            .block_on(
                sqlx::query_scalar(
                    "select coalesce((select seq from files where id = $1), \
                     (select seq_floor from file_seq_floors where file_id = $1), 0)::bigint",
                )
                .bind(room)
                .fetch_one(&self.pool),
            )
            .map_err(db_err)?;
        Ok(from_db_seq(seq))
    }

    /// The number before the first op of the room's log; the head of a row with no ops; the floor the next row of that
    /// name starts from when there is none (see [`meldframe_host::Store::seq_floor`]).
    pub(crate) fn floor_of(&self, room: &str) -> Result<u64, StoreError> {
        let seq: i64 = self
            .block_on(
                sqlx::query_scalar(
                    "select coalesce((select min(seq) - 1 from ops where file_id = $1), \
                     (select seq from files where id = $1), \
                     (select seq_floor from file_seq_floors where file_id = $1), 0)::bigint",
                )
                .bind(room)
                .fetch_one(&self.pool),
            )
            .map_err(db_err)?;
        Ok(from_db_seq(seq))
    }
}
