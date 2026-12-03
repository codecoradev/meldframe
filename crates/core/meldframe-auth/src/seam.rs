//! The authentication seam: a credential in, an identity or the reason there is none out.

use crate::{AuthError, Credential, Identity, RevocationBus, SessionRef};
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

    /// Whether the sign-in session of an identity this authenticator made is still current: it has not been revoked
    /// and is inside its limits. A socket asks it for every frame it receives and from time to time between frames,
    /// so the answer must cost no I/O. The default is **no**: an authenticator that makes an identity with a session
    /// and does not say whether it still lives ends the sockets that hold it.
    fn is_current(&self, _session: &SessionRef) -> bool {
        false
    }

    /// A frame of the client's own (an op or a request, never a ping, and never anything the server sent) arrived on
    /// a socket bound to `session`: the session was used, which is what restarts its idle limit. Does nothing by
    /// default.
    fn active(&self, _session: &SessionRef) {}

    /// The bus the authenticator announces revoked sessions on, when it has one: sockets read its epoch on their own
    /// tick and ask [`Authenticator::is_current`] when it moves. None by default, and then they ask on a slower tick.
    fn revocations(&self) -> Option<&RevocationBus> {
        None
    }
}
