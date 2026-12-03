//! Who is calling (ADR-0022): the authentication seam, the credential a caller presents and the identity it is
//! answered with, and the pure rules for reading a cookie and judging an `Origin`.
//!
//! This crate is portable: no IO, no clock, no async runtime, and no `async-trait`. The seam, [`Authenticator`], is
//! written as a boxed future, [`AuthFuture`], which any executor (or none, for a ready answer) can drive; every
//! route of the HTTP crate waits for it. Nothing here builds a person: a credential that is not a verified sign-in is
//! an agent, as [`meldframe_principal`] says.

mod cookie;
mod credential;
mod dev;
mod identity;
mod origin;
mod seam;

pub use cookie::{
    CookieError, MAX_COOKIE_BYTES, MAX_COOKIE_PAIRS, MAX_COOKIE_VALUE, SESSION_COOKIE,
    SESSION_COOKIE_PLAIN, cookie_value,
};
pub use credential::Credential;
pub use dev::{
    DevTokens, DevTokensRefused, MIN_TOKEN_LEN, SpecError, check_dev_listen,
    check_dev_tokens_allowed, dev_tokens_warning,
};
pub use identity::{AuthError, Identity};
pub use origin::{OriginError, PublicOrigin, origin_ok, origin_required};
pub use seam::{AuthFuture, Authenticator};
