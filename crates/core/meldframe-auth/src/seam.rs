//! The authentication seam: a credential in, an identity or the reason there is none out.

use crate::{AuthError, Credential, Identity};
use std::future::Future;
use std::pin::Pin;

/// The answer of an [`Authenticator`]: a boxed future, so the trait stays object safe with no `async-trait` crate
/// and no runtime. It borrows the authenticator and the credential for as long as it runs.
pub type AuthFuture<'a> = Pin<Box<dyn Future<Output = Result<Identity, AuthError>> + Send + 'a>>;

/// Turns a credential into an identity, and may say it cannot ([`AuthError::Unavailable`]). Gatehouse implements it
/// in M2 (ADR-0006, ADR-0022); until then [`crate::DevTokens`] and the test fixtures do. The workspace of a call
/// comes only from here, never from the request.
///
/// Every route of the HTTP crate waits for the answer, for at most the call's time limit, and a provider that has
/// not answered by then is unavailable to the caller. The future is dropped then, and when a request is given up
/// on, so it must be safe to drop: a first poll must not spend a budget or use up a one-shot credential.
pub trait Authenticator: Send + Sync {
    /// The identity behind `credential`, or why there is none: a credential that is not valid is
    /// [`AuthError::Unauthenticated`], a provider that cannot answer is [`AuthError::Unavailable`].
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a>;
}
