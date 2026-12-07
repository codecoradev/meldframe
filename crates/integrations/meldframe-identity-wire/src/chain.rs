//! The one authenticator of the server: it tells the credentials apart and sends each to the authenticator that reads it.
//!
//! - a **cookie** is a person's session: `SessionAuthenticator` of the sign-in routes;
//! - a **bearer token** is, in a development build that has development tokens, first looked up in that table (a token
//!   that is in it is that principal), and then judged as an agent's access token by `BearerResolver`;
//! - what ends a socket (`is_current`, `active`, `revocations`) is asked of the one that made the identity: a reference
//!   that names a grant (`LiveGrants::owns`) is the resolver's, any other is a session's. Both announce on the one
//!   bus, which this type exposes, because that is the one place the sockets read.
//!
//! Which credential is the transport's business, not this type's: `/mcp` takes bearer tokens only and the pages' routes
//! read the cookie, as before.

use meldframe_auth::{
    AuthError, AuthFuture, Authenticator, Credential, LiveGrants, RevocationBus, SessionRef,
};
use std::sync::Arc;

/// See the module documentation.
pub(crate) struct Chain {
    pub(crate) sessions: Arc<dyn Authenticator>,
    pub(crate) agents: Arc<dyn Authenticator>,
    pub(crate) dev: Option<Arc<dyn Authenticator>>,
    pub(crate) bus: Arc<RevocationBus>,
}

impl std::fmt::Debug for Chain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Chain")
            .field("dev", &self.dev.is_some())
            .finish_non_exhaustive()
    }
}

impl Authenticator for Chain {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(async move {
            let Some(token) = credential.as_bearer() else {
                return self.sessions.authenticate(credential).await;
            };
            if let Some(dev) = &self.dev {
                match dev.authenticate(Credential::bearer(token)).await {
                    Err(AuthError::Unauthenticated) => {}
                    // A development token, or an answer that is not "no such token": either is the answer.
                    answer => return answer,
                }
            }
            self.agents.authenticate(credential).await
        })
    }

    fn is_current(&self, session: &SessionRef) -> bool {
        if LiveGrants::owns(session) {
            self.agents.is_current(session)
        } else {
            self.sessions.is_current(session)
        }
    }

    fn active(&self, session: &SessionRef) {
        if !LiveGrants::owns(session) {
            self.sessions.active(session);
        }
    }

    fn revocations(&self) -> Option<&RevocationBus> {
        Some(&self.bus)
    }
}
