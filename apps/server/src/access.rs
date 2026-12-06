//! Who may come in (ADR-0022, slice 13a): the one place that decides which credentials the server takes.
//!
//! - A sign-in configuration (`MELDFRAME_OIDC_*`) gives the cookie of a person and the bearer token of an agent, over
//!   the assembly of `meldframe-identity-wire`.
//! - A development build with `MELDFRAME_DEV_TOKENS` also takes those tokens, tried first, on loopback only.
//! - With neither the server does not start: it is never open.

use crate::dev::Dev;
use meldframe_http::Authenticator;
use meldframe_identity_wire::{Config, Options, Wired, wire_memory, wire_postgres};
use meldframe_server::Backing;
use std::net::SocketAddr;
use std::sync::Arc;

/// What the server takes credentials with.
pub(crate) struct Access {
    /// The authenticator of the server's state.
    pub(crate) auth: Arc<dyn Authenticator>,
    /// The sign-in assembly, when the server has an OIDC configuration.
    pub(crate) wired: Option<Wired>,
}

/// The words of a start with no way to sign in.
const NOTHING: &str = "no way to sign in: set MELDFRAME_PUBLIC_ORIGIN, MELDFRAME_OIDC_ISSUER, MELDFRAME_OIDC_CLIENT_ID and MELDFRAME_OIDC_CLIENT_SECRET (or MELDFRAME_OIDC_CLIENT_SECRET_FILE)";

/// The same, in a build that has development tokens.
const NOTHING_DEV: &str = "no way to sign in: set MELDFRAME_DEV_TOKENS to token:workspace:actor entries, comma separated (a development build), or the sign-in configuration: MELDFRAME_PUBLIC_ORIGIN, MELDFRAME_OIDC_ISSUER, MELDFRAME_OIDC_CLIENT_ID and MELDFRAME_OIDC_CLIENT_SECRET (or MELDFRAME_OIDC_CLIENT_SECRET_FILE)";

/// Decides the credentials of the server from what the environment said (`oidc`, `dev`), for a server that listens on
/// `addr` in a build of the profile `release`, and builds the assembly over the store of the files.
pub(crate) fn assemble(
    oidc: Option<Config>,
    dev: &Dev,
    addr: SocketAddr,
    release: bool,
    backing: &Backing,
    approver: Arc<dyn meldframe_http_approvals::Approver>,
) -> Result<Access, Box<dyn std::error::Error>> {
    let dev_auth = match dev.is_set() {
        true => Some(dev.authenticator(addr, release)?),
        false => None,
    };
    let Some(config) = oidc else {
        return match dev_auth {
            Some(auth) => Ok(Access { auth, wired: None }),
            None => Err(nothing().into()),
        };
    };
    let options = Options { dev: dev_auth };
    let wired = match backing {
        Backing::Memory(_) => wire_memory(config, approver, options)?,
        Backing::Postgres(store) => wire_postgres(config, store.clone(), approver, options)?,
    };
    Ok(Access {
        auth: wired.authenticator(),
        wired: Some(wired),
    })
}

fn nothing() -> &'static str {
    if cfg!(feature = "dev-tokens") {
        NOTHING_DEV
    } else {
        NOTHING
    }
}
