//! The two authentication seams, the synchronous one of the first server and the asynchronous one that replaces it.

use crate::{AuthError, Credential, Identity};
use meldframe_principal::Principal;
use std::future::Future;
use std::pin::Pin;

/// The answer of an [`AsyncAuthenticator`]: a boxed future, so the trait stays object safe with no `async-trait`
/// crate and no runtime. It borrows the authenticator and the credential for as long as it runs.
pub type AuthFuture<'a> = Pin<Box<dyn Future<Output = Result<Identity, AuthError>> + Send + 'a>>;

/// Turns a bearer token into a principal, with no way to say "unavailable". Gatehouse replaces it in M2 (ADR-0006,
/// ADR-0022); until then [`crate::DevTokens`] and the test fixtures implement it, and the blanket adapter below lifts
/// each of them to an [`AsyncAuthenticator`]. The workspace of a call comes only from here, never from the request.
pub trait Authenticator: Send + Sync {
    /// The principal behind `token`, or `None` for an unknown or revoked one.
    fn authenticate(&self, token: &str) -> Option<Principal>;
}

/// Turns a credential into an identity, and may say it cannot ([`AuthError::Unavailable`]). The interim name keeps
/// two traits called `Authenticator` from coexisting; once the HTTP crate has moved to this one (slice 2c) it takes
/// the final name, and so does its method.
///
/// Every route of the HTTP crate waits for the answer, for at most the call's time limit, and a provider that has not
/// answered by then is unavailable to the caller. The future is dropped then, and when a request is given up on, so it
/// must be safe to drop: a first poll must not spend a budget or use up a one-shot credential.
pub trait AsyncAuthenticator: Send + Sync {
    /// The identity behind `credential`, or why there is none. The method has its own name for the interim, so a
    /// type that is both (every synchronous authenticator is) can be called without a qualified path.
    fn authenticate_async<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a>;
}

/// Every synchronous authenticator is an asynchronous one that is always ready: a known bearer token is an identity,
/// anything else (an unknown token, a credential of a kind it does not know) is unauthenticated, never unavailable.
impl<T: Authenticator + ?Sized> AsyncAuthenticator for T {
    fn authenticate_async<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        let answer = credential
            .as_bearer()
            .and_then(|token| self.authenticate(token))
            .map(Identity::new)
            .ok_or(AuthError::Unauthenticated);
        Box::pin(std::future::ready(answer))
    }
}
