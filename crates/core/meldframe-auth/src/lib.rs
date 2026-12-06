//! Who is calling (ADR-0022): the authentication seam, the credential a caller presents and the identity it is
//! answered with, and the pure rules for reading a cookie and judging an `Origin`.
//!
//! This crate is portable: no IO, no clock of its own (the host hands one in), no async runtime, and no
//! `async-trait`. The seam, [`Authenticator`], is written as a boxed future, [`AuthFuture`], which any executor (or
//! none, for a ready answer) can drive; every route of the HTTP crate waits for it. A person is built in one place,
//! [`SessionAuthenticator`], once a [`SessionLookup`] has vouched for the session of a cookie and it is inside its
//! limits; a credential that is not a verified sign-in is an agent, as [`meldframe_principal`] says. A session that
//! ends reaches the sockets it opened through [`RevocationBus`] and is asked after by [`Authenticator::is_current`].

mod bus;
mod cookie;
mod credential;
mod dev;
mod dev_persons;
mod identity;
mod live_grants;
mod origin;
mod seam;
mod session;
mod sessions;

pub use bus::{RevocationBus, Revoked};
pub use cookie::{
    CookieError, LOGIN_COOKIE, LOGIN_COOKIE_PLAIN, MAX_COOKIE_BYTES, MAX_COOKIE_PAIRS,
    MAX_COOKIE_VALUE, SESSION_COOKIE, SESSION_COOKIE_PLAIN, cookie_value,
};
pub use credential::Credential;
pub use dev::{
    DevTokens, DevTokensRefused, MIN_TOKEN_LEN, SpecError, check_dev_listen,
    check_dev_tokens_allowed, dev_tokens_warning,
};
pub use dev_persons::{DevPersons, MAX_PERSONS, PersonsError, VAR as DEV_PERSONS_VAR};
pub use identity::{AuthError, Denial, Identity};
pub use live_grants::{LiveGrants, MAX_LIVE_GRANTS, NotAdmitted};
pub use origin::{OriginError, PublicOrigin, origin_ok, origin_required};
pub use seam::{AuthFuture, Authenticator};
pub use session::{LookupFuture, SessionLimits, SessionLookup, SessionRecord, SessionRef};
pub use sessions::{MAX_INDEXED, SessionAuthenticator, TOUCH_EVERY_MS, WallClock};
