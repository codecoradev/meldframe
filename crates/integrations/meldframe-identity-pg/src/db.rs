//! What every module of the adapter shares: the numbers of the schema, the one way a database error becomes an
//! [`IdentityError`], the transaction and the advisory lock.
//!
//! Time is never read here. A column of milliseconds is written from the `now_ms` a caller passed, after
//! [`check_time`] refused one that a `bigint` cannot hold, so the clock of every row is the clock of the call.

use meldframe_identity::{IdentityError, check_time};
use sqlx::{PgConnection, Postgres, Transaction};

/// A transaction on the store's pool.
pub(crate) type Tx<'a> = Transaction<'a, Postgres>;

/// A time as a `bigint` column holds it, by the one rule of the log's store. Every caller has passed [`check_time`], so
/// the clamp never changes a value.
pub(crate) use meldframe_store_pg::db_i64 as ms;

/// A `bigint` column as a time; a negative value (which no writer makes, the schema checks it) reads as 0.
pub(crate) fn from_ms(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// A time that a call takes, checked and as a column value in one step.
pub(crate) fn time(n: u64) -> Result<i64, IdentityError> {
    check_time(n).map(ms)
}

/// A database error as the seam's: the backend cannot answer. The error says nothing of what it was about (a
/// `Database` error carries the row it refused, which may hold a subject or a session name); the class and the name of
/// the constraint, which hold no data, go to standard error so that a person who runs the server can tell a database
/// that is down from a rule that refused.
pub(crate) fn unavailable(e: sqlx::Error) -> IdentityError {
    match &e {
        sqlx::Error::Database(d) => eprintln!(
            "identity-pg: the database refused a statement (SQLSTATE {}, constraint {})",
            d.code().as_deref().unwrap_or("-"),
            d.constraint().unwrap_or("-")
        ),
        other => eprintln!("identity-pg: the database did not answer ({})", kind(other)),
    }
    IdentityError::Unavailable
}

/// The kind of a non-database error, without its text.
fn kind(e: &sqlx::Error) -> &'static str {
    match e {
        sqlx::Error::Io(_) => "io",
        sqlx::Error::Tls(_) => "tls",
        sqlx::Error::PoolTimedOut => "pool timed out",
        sqlx::Error::PoolClosed => "pool closed",
        sqlx::Error::WorkerCrashed => "worker crashed",
        _ => "other",
    }
}

/// Whether a statement failed on a unique index or a primary key: a name that is taken, to the second writer of two.
pub(crate) fn is_taken(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

/// Take a lock for this transaction, named by a text and the schema it is asked in (two schemas on one database, as the
/// tests make them, never wait for each other), and held until the transaction ends. Every adapter call that counts and
/// then inserts takes the lock of what it counts first, in one order only: the person, then the workspace.
pub(crate) async fn lock(conn: &mut PgConnection, name: &str) -> Result<(), IdentityError> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended(current_schema() || ':' || $1, 0))")
        .bind(name)
        .execute(conn)
        .await
        .map_err(unavailable)?;
    Ok(())
}

/// The name of the lock of one person: their sessions, their grants, their disabling.
pub(crate) fn person_lock(person: &str) -> String {
    format!("identity-person:{person}")
}

#[cfg(test)]
mod tests {
    use super::{from_ms, ms, time};

    #[test]
    fn a_time_past_the_column_is_refused_and_one_inside_it_is_kept() {
        assert_eq!(time(0), Ok(0));
        assert_eq!(time(i64::MAX as u64), Ok(i64::MAX));
        assert!(time(i64::MAX as u64 + 1).is_err());
        assert_eq!(ms(u64::MAX), i64::MAX);
        assert_eq!(from_ms(-1), 0);
        assert_eq!(from_ms(5), 5);
    }
}
