//! `meldframe-server admin ...` (ADR-0022, slice 12): the three things an operator does to the people of a server with
//! no screen for it, run from the command line against the same database the server serves.
//!
//! - `admin disable-person <person_id>`: the person cannot sign in again, every session of theirs ends and every live
//!   grant is revoked (the identity seam's `disable`); the log gets a `sign_out` row and a `grant_revoked` row for each
//!   grant, all with the code `person_disabled`.
//! - `admin list-refused [--limit N]`: the subjects that were refused sign-up, the latest first (the auth log keeps one
//!   row for each subject for each day), for the owner to read.
//! - `admin allow-subject <subject>`: puts a subject of the configured provider (`MELDFRAME_OIDC_ISSUER`) on the
//!   allow-list, so that its next sign-in makes the person. Idempotent.
//!
//! The command is a separate process, so it writes to the store and cannot reach a running server's memory: the
//! sessions of a disabled person are ended in the database and no session is made for them again, but the server that
//! is already running keeps the sessions it has indexed (and their open sockets) until their own idle or absolute
//! limit or until it restarts. The command says so when it ends sessions. The agent grants are revoked in the store;
//! the open socket of an agent is closed through `meldframe_auth::LiveGrants`, which is an index in the memory of the
//! server, so the same process boundary keeps the command from closing it.
//! `from_args` is the one entry the server's `main` calls, before it reads anything else.

mod command;
mod entry;
mod run;

pub use command::{Command, USAGE, parse};
pub use entry::from_args;
pub use run::{AdminError, execute};
