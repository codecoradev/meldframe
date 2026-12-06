//! The resolver of an agent's bearer token (ADR-0022, slice 15c): the `Authenticator` that stands behind `/mcp` and every
//! route that takes a bearer credential, so that a token Gatehouse issued becomes a principal, a waiting grant or a
//! refusal.
//!
//! One call is, in this order:
//!
//! 1. only a bearer credential is read (a session cookie is none, and a person is never made here: the principal is
//!    always an agent, as the kind is the credential's, [`meldframe_principal`]);
//! 2. a token over 4,096 bytes is refused before anything is fetched;
//! 3. the key set is asked for from the OIDC client ([`OidcClient::keys_for_token`]: cached, served stale when the
//!    provider cannot be reached, one refetch a minute for a key it does not have); a provider that cannot answer is
//!    [`AuthError::Unavailable`] (a 503, retryable, no challenge), never a wrong token;
//! 3. the token is judged by `meldframe-oidc` ([`verify_access_token`]: the signature, `iss`, `aud` equal to
//!    [`Protected::resource`], the times, a life of at most 24 hours, the claims only an access token carries, and with
//!    [`TierMode::Required`] the tier words); a token that breaks a rule is [`AuthError::Unauthenticated`], whose answer
//!    is the `invalid_token` challenge;
//! 4. the grant table is asked about the pair (person of the subject, client) through the synchronous
//!    [`IdentityStore`] seam, on a blocking thread, and it is asked on every call and never cached for a period (no JWT
//!    can be revoked at the provider before `exp`, so the table is the revocation): an active grant is the principal
//!    `agent:<grant id>` in the grant's workspace holding the tiers of the token within the grant's cap; a token of a
//!    pair with no grant makes a pending one; every other answer of the table is an [`AuthError::Denied`] (a 403, never
//!    a challenge, so a client does not send the person round authorization again).
//!
//! The time is a wall clock in milliseconds handed in, so a test moves it; the entropy of a new grant's id is handed
//! in too (this crate draws none). Nothing printed by `Debug` or `Display` repeats a token, a subject, a client id or a
//! secret, and an [`Observer`] is told one stable code for each refusal, for the log and the auth log of the server,
//! which this crate writes none of.

use crate::Protected;
use crate::admit::{self, Asked};
use meldframe_auth::{
    AuthError, AuthFuture, Authenticator, Credential, Denial, Identity, LiveGrants, NotAdmitted,
    RevocationBus, SessionRef, WallClock,
};
use meldframe_http_oidc::OidcClient;
use meldframe_identity::{ID_ENTROPY, IdentityStore};
use meldframe_oidc::{AccessRules, MAX_ACCESS_TOKEN, TierMode, verify_access_token};
use std::sync::{Arc, Mutex};

/// The bytes of entropy of the id of a new grant (100 bits are used), drawn by the host for every call that might make
/// one. A source that gives the same bytes twice gives one grant the same id twice, and the store refuses the second.
pub type Entropy = Arc<dyn Fn() -> [u8; ID_ENTROPY] + Send + Sync>;

/// Told one stable code for each call that is refused or cannot be answered (`audience_mismatch`,
/// `grant_pending`, `keys_unavailable`, ...). It repeats nothing a token said.
pub type Observer = Arc<dyn Fn(&'static str) + Send + Sync>;

/// The `Authenticator` for an agent's bearer token over the grants of an identity store `S`.
///
/// The store is shared behind a lock like the one the cookie authenticator reads (`IdentitySessions`), and a call holds
/// the lock for one store call on a blocking thread. A store that blocks on a runtime of its own (`PgIdentity`) is
/// therefore never driven from a task of the server's runtime, current-thread or not.
pub struct BearerResolver<S> {
    oidc: OidcClient,
    resource: meldframe_oidc::Resource,
    mode: TierMode,
    store: Arc<Mutex<S>>,
    clock: WallClock,
    entropy: Entropy,
    observer: Option<Observer>,
    live: Option<Arc<LiveGrants>>,
}

impl<S> std::fmt::Debug for BearerResolver<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BearerResolver")
            .field("resource", &self.resource)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl<S: IdentityStore + Send + 'static> BearerResolver<S> {
    /// A resolver for the tokens of the issuer `oidc` is set up for, made for the resource of `protected` (its `aud`) and
    /// in its tier mode, over the grants of `store`, at the time of `clock` (milliseconds since the epoch).
    pub fn new(
        oidc: OidcClient,
        protected: &Protected,
        store: Arc<Mutex<S>>,
        clock: WallClock,
        entropy: Entropy,
    ) -> Self {
        BearerResolver {
            oidc,
            resource: protected.resource().clone(),
            mode: protected.mode(),
            store,
            clock,
            entropy,
            observer: None,
            live: None,
        }
    }

    /// The same resolver, binding the sockets opened with an agent's token to its grant (slice 16a): the identity of an
    /// active grant carries [`LiveGrants::session`], the grant is [`LiveGrants::admit`]ted to `live`, and this resolver
    /// answers [`Authenticator::is_current`] and [`Authenticator::revocations`] for it. A route that ends a grant calls
    /// [`LiveGrants::end`] after the table says so, and the sockets of its tokens close with `session_ended`. Without it
    /// a socket opened with a token ends at the token's `exp` and not before. A server that composes this resolver with
    /// another authenticator sends the references [`LiveGrants::owns`] to this one.
    pub fn bound(mut self, live: Arc<LiveGrants>) -> Self {
        self.live = Some(live);
        self
    }

    /// The same resolver, telling `observer` the code of each refusal.
    pub fn observed(mut self, observer: Observer) -> Self {
        self.observer = Some(observer);
        self
    }

    fn told(&self, code: &'static str) {
        if let Some(observer) = &self.observer {
            observer(code);
        }
    }

    fn unauthenticated(&self, code: &'static str) -> AuthError {
        self.told(code);
        AuthError::Unauthenticated
    }

    fn unavailable(&self, code: &'static str, why: String) -> AuthError {
        self.told(code);
        AuthError::Unavailable(why)
    }

    async fn resolve(&self, token: &str) -> Result<Identity, AuthError> {
        if token.len() > MAX_ACCESS_TOKEN {
            return Err(self.unauthenticated("access_token_too_long"));
        }
        // The key set before the token is read: nothing of the token is trusted, and a provider that is out of reach is
        // an outage, not a refusal of the token.
        let keys = match self.oidc.keys_for_token(token).await {
            Ok(keys) => keys,
            Err(e) => {
                return Err(
                    self.unavailable("keys_unavailable", format!("the key set: {}", e.code()))
                );
            }
        };
        let now_ms = (self.clock)();
        let issuer = self.oidc.settings().issuer();
        let rules =
            AccessRules::new(issuer, &self.resource, now_ms / 1000, self.mode).map_err(|_| {
                self.unavailable("resolver_settings", "the resolver has no issuer".into())
            })?;
        let access = verify_access_token(token, &keys, &rules)
            .map_err(|e| self.unauthenticated(e.code()))?;
        let asked = match Asked::of(issuer, &access, &self.entropy) {
            Ok(asked) => asked,
            Err(code) => return Err(self.unauthenticated(code)),
        };
        // The epoch of the bus is read before the table is asked, so a revoke that lands during the question is seen.
        let epoch = self.live.as_ref().map(|live| live.epoch());
        let admission = admit::ask(&self.store, asked, now_ms)
            .await
            .map_err(|why| self.unavailable("identity_unavailable", why))?;
        let identity = admit::identity(admission, &access).inspect_err(|e| {
            if let AuthError::Denied(d) = e {
                self.told(d.code());
            }
        })?;
        self.bind(identity, epoch)
    }

    /// The identity bound to its grant's sockets, when this resolver was made with an index of them.
    fn bind(&self, identity: Identity, epoch: Option<u64>) -> Result<Identity, AuthError> {
        let (Some(live), Some(epoch)) = (&self.live, epoch) else {
            return Ok(identity);
        };
        // An identity of an active grant always has the grant's actor (`admit::identity` makes it).
        let Some(id) = identity.principal().grant_id().map(str::to_owned) else {
            return Err(self.unavailable("grant_unbound", "an agent with no grant id".into()));
        };
        match live.admit(&id, epoch) {
            Ok(session) => Ok(identity.with_session(session)),
            Err(NotAdmitted::Ended) => {
                self.told(Denial::GrantRevoked.code());
                Err(AuthError::Denied(Denial::GrantRevoked))
            }
            Err(NotAdmitted::Unavailable) => Err(self.unavailable(
                "grants_live_unavailable",
                "grants were ended while the table was read, or too many are open".into(),
            )),
        }
    }
}

impl<S: IdentityStore + Send + 'static> Authenticator for BearerResolver<S> {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(async move {
            match credential.as_bearer() {
                Some(token) => self.resolve(token).await,
                // A cookie is a person's, and this resolver makes no person: it is not a credential here.
                None => Err(self.unauthenticated("credential_not_bearer")),
            }
        })
    }

    fn is_current(&self, session: &SessionRef) -> bool {
        self.live
            .as_ref()
            .is_some_and(|live| live.is_current(session))
    }

    fn revocations(&self) -> Option<&RevocationBus> {
        self.live.as_ref().map(|live| &**live.bus())
    }
}
