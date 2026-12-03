//! Who is calling (ADR-0022): the authentication seam, the credential a caller presents and the identity it is
//! answered with.
//!
//! This crate is portable: no IO, no clock, no async runtime, and no `async-trait`. The seam, [`Authenticator`], is
//! written as a boxed future, [`AuthFuture`], which any executor (or none, for a ready answer) can drive; every
//! route of the HTTP crate waits for it. Nothing here builds a person: a credential that is not a verified sign-in is
//! an agent, as [`meldframe_principal`] says.

mod credential;
mod dev;
mod identity;
mod seam;

pub use credential::Credential;
pub use dev::{
    DevTokens, DevTokensRefused, MIN_TOKEN_LEN, SpecError, check_dev_listen,
    check_dev_tokens_allowed, dev_tokens_warning,
};
pub use identity::{AuthError, Identity};
pub use seam::{AuthFuture, Authenticator};
