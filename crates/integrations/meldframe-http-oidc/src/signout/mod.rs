//! Sign out and back-channel logout (ADR-0022, slice 12): the two routes that end sessions, and what both do when a
//! session ends.
//!
//! [`SignOutRoutes`] is built from the [`crate::SignInRoutes`] of the same store, client and clock (so the session a
//! sign-in made is the session a sign-out ends) and mounted beside them.
//!
//! - `logout`: `POST /v1/session/logout`, a person's own sign-out of this session or of every session, by cookie and
//!   from the page of this server.
//! - `backchannel`: `POST /v1/auth/backchannel-logout`, the provider's call, judged by the token alone.
//! - `body`: the bounded reading of a body and of its media type, which both routes share.
//! - `routes`: the router, the configuration and the shared state.
//!
//! A session that ends is ended in the store first and then in the authenticator, which publishes its name on the
//! revocation bus; the open sockets of that session close with 4401 `session_ended` through the machinery of slice 3b.

mod backchannel;
mod body;
mod logout;
mod routes;

pub use routes::{BACKCHANNEL_PATH, LOGOUT_PATH, SignOutConfig, SignOutRoutes};
