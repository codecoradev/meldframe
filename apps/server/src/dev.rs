//! Development tokens (ADR-0022, slice 13a): the one place that reads `MELDFRAME_DEV_TOKENS` and builds the table.
//!
//! The cargo feature `dev-tokens` is opt-in and is not in `default`: the recipes of development turn it on, a release
//! build does not have it and does not name the type. With the feature off, a development variable that is set stops
//! the start and the message names it, so a release host with a left-over variable never runs with tokens it was not
//! built for. With the feature on in a release profile, tokens that are configured stop the start with no override.

use meldframe_http::Authenticator;
use std::net::SocketAddr;
use std::sync::Arc;

/// The variables that only a development build reads.
#[cfg(not(feature = "dev-tokens"))]
const VARIABLES: [&str; 3] = [
    "MELDFRAME_DEV_TOKENS",
    "MELDFRAME_REVIEWERS",
    "MELDFRAME_DEV_TOKEN_KINDS",
];

/// What the environment says about development tokens: read and checked at start, before anything is opened.
pub(crate) struct Dev(Inner);

impl Dev {
    /// Whether a table of development tokens is configured.
    pub(crate) fn is_set(&self) -> bool {
        self.0.is_set()
    }

    /// The table as the authenticator of the server, after the checks that need the address and the profile: a release
    /// profile refuses, and plain HTTP carries the tokens only on loopback unless `MELDFRAME_ALLOW_DEV_PUBLIC=1`.
    pub(crate) fn authenticator(
        &self,
        addr: SocketAddr,
        release: bool,
    ) -> Result<Arc<dyn Authenticator>, Box<dyn std::error::Error>> {
        self.0.authenticator(addr, release)
    }
}

/// The environment's development variables.
pub(crate) fn read() -> Result<Dev, String> {
    Inner::read().map(Dev)
}

#[cfg(not(feature = "dev-tokens"))]
use off::Inner;
#[cfg(feature = "dev-tokens")]
use on::Inner;

#[cfg(feature = "dev-tokens")]
mod on {
    use super::*;
    use meldframe_http::{
        DEV_PERSONS_VAR, DevPersons, DevTokens, check_dev_listen, check_dev_tokens_allowed,
    };

    pub(super) struct Inner(Option<Arc<DevTokens>>);

    impl Inner {
        pub(super) fn read() -> Result<Self, String> {
            // Which tokens are people (ADR-0022, slice 14): read first, so a bad list fails before any side effect.
            let persons = match std::env::var(DEV_PERSONS_VAR) {
                Err(std::env::VarError::NotPresent) => DevPersons::default(),
                Err(std::env::VarError::NotUnicode(_)) => {
                    return Err(format!("{DEV_PERSONS_VAR} is not valid text"));
                }
                Ok(spec) => {
                    DevPersons::parse(&spec).map_err(|e| format!("{DEV_PERSONS_VAR}: {e}"))?
                }
            };
            let Ok(spec) = std::env::var("MELDFRAME_DEV_TOKENS") else {
                return Ok(Inner(None));
            };
            let mut tokens = DevTokens::parse(&spec).map_err(|e| e.to_string())?;
            // The kind of a development token is server configuration: `token=kind` entries, never a claim of the
            // caller.
            if let Ok(kinds) = std::env::var("MELDFRAME_DEV_TOKEN_KINDS") {
                tokens = tokens
                    .with_kinds(&kinds)
                    .map_err(|e| format!("MELDFRAME_DEV_TOKEN_KINDS: {e}"))?;
            }
            // The one place a development token is given the kind `Person`, so the review setter and the checkpoint
            // routes, which read the kind, have someone to say yes to. Independent of the client kind above.
            let tokens = tokens.with_persons(&persons);
            if !persons.is_empty() && tokens.person_count() == 0 {
                eprintln!(
                    "WARNING: {DEV_PERSONS_VAR} names no actor of MELDFRAME_DEV_TOKENS: no development token is a person, so nobody may review a batch or make a checkpoint"
                );
            }
            Ok(Inner(Some(Arc::new(tokens))))
        }

        pub(super) fn is_set(&self) -> bool {
            self.0.is_some()
        }

        pub(super) fn authenticator(
            &self,
            addr: SocketAddr,
            release: bool,
        ) -> Result<Arc<dyn Authenticator>, Box<dyn std::error::Error>> {
            let Some(tokens) = &self.0 else {
                return Err("no development tokens are configured".into());
            };
            check_dev_tokens_allowed(release)?;
            check_dev_listen(
                addr,
                std::env::var("MELDFRAME_ALLOW_DEV_PUBLIC").ok().as_deref(),
            )?;
            Ok(tokens.clone())
        }
    }
}

#[cfg(not(feature = "dev-tokens"))]
mod off {
    use super::*;

    pub(super) struct Inner;

    impl Inner {
        pub(super) fn read() -> Result<Self, String> {
            for name in VARIABLES {
                if std::env::var_os(name).is_some() {
                    return Err(format!(
                        "{name} is set, but this build has no development tokens (the `dev-tokens` cargo feature is off): unset it and use the sign-in configuration (MELDFRAME_OIDC_*)"
                    ));
                }
            }
            Ok(Inner)
        }

        pub(super) fn is_set(&self) -> bool {
            false
        }

        pub(super) fn authenticator(
            &self,
            _addr: SocketAddr,
            _release: bool,
        ) -> Result<Arc<dyn Authenticator>, Box<dyn std::error::Error>> {
            Err("this build has no development tokens".into())
        }
    }
}
