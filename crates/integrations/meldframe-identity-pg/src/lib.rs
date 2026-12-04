//! The Postgres adapter of the identity seam (ADR-0022, slice 8): [`PgIdentity`] is an `IdentityStore` over the pool and
//! the runtime of `PgStore`, on the tables of `migrations/0009_identity.sql`, and it passes the same contract the memory
//! adapter does (`store_contract!`, unchanged). Beside the seam it keeps the auth log (`events`), the `jti` set of
//! logout tokens and the janitor, which the seam has no place for.
//!
//! The rules that decide are Rust, in `meldframe-identity` and `meldframe-auth`, and are called here and never copied: the
//! limits of a session, which sessions hold one of the ten slots, the judgement of a token against its pair of grants,
//! the bounds, the backoff of a revoke. The database holds the shape, the keys and the few things no bug may store (one
//! live grant for each person and client, a session that comes back, an event that is edited); the one rule written in
//! SQL as well, the purge of the janitor, is held to its Rust twin at every boundary by a test.
//!
//! Time is an argument, never the database's clock; so is every id and secret. Every call that counts and then inserts
//! (people, the ten sessions of a person, the 1,000 live attempts, the grants of a person and a workspace, the refused
//! sign-ins of a day) does both under a `pg_advisory_xact_lock`, in one order (people, person, workspace), so the caps
//! hold when calls run at once; `tests/concurrent.rs` runs them in threads. What is stored is names (SHA-256 of a
//! cookie), ids and codes: no cookie value, token, email or address.

mod attempts;
mod db;
mod events;
mod grants;
mod janitor;
mod lookups;
mod people;
mod revokes;
mod rows;
mod seam;
mod sessions;
mod store;

pub use events::{AuthEvent, EventKind, MAX_REFUSED_PER_DAY, NewEvent, Recorded, Refused, day_of};
pub use janitor::{Cleaned, EVENT_RETENTION_MS};
pub use store::PgIdentity;
