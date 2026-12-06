//! The entry the server's `main` calls: reads the command line, the database and the provider from the environment and
//! runs one admin command against Postgres.

use super::{AdminError, execute, parse};
use meldframe_identity_pg::PgIdentity;
use meldframe_store_pg::PgStore;
use std::io::Write;

/// The variable that names the database, as for the server.
const DATABASE: &str = "DATABASE_URL";
/// The variable that names the provider, as for the server.
const ISSUER: &str = "MELDFRAME_OIDC_ISSUER";

/// Runs the command when `args` (the whole command line, program name first) is `admin ...`: the exit code, or nothing
/// when it is not an admin command and the server goes on to start. The database is `DATABASE_URL` (a command with no
/// database is refused, never served from memory: there would be nothing to act on), the provider `MELDFRAME_OIDC_ISSUER`.
pub fn from_args(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some("admin") {
        return None;
    }
    let mut out = std::io::stdout();
    let code = match run_pg(&args[2..], &mut out) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("meldframe-server admin: {error}");
            error.exit_code()
        }
    };
    let _ = out.flush();
    Some(code)
}

fn run_pg(args: &[String], out: &mut dyn Write) -> Result<(), AdminError> {
    let command = parse(args)?;
    let url = std::env::var(DATABASE).map_err(|_| AdminError::Setup("DATABASE_URL is not set"))?;
    let issuer = std::env::var(ISSUER).unwrap_or_default();
    let store =
        PgStore::connect(&url).map_err(|_| AdminError::Setup("the database is not reachable"))?;
    let mut identity = PgIdentity::new(store);
    let log = identity.clone();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    execute(&command, &issuer, &mut identity, &log, now, out)
}
