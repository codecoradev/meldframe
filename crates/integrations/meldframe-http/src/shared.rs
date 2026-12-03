//! The state of one router: every transport shares it, so there is one path to the submitter and one set
//! of limits.

use crate::auth::{
    AsyncAuthenticator, Authenticator, Credential, Identity, bearer, client_version, refusal,
};
use crate::config::Config;
use crate::reply::{Failure, Reply};
use crate::shutdown::Shutdown;
use crate::slots::Slots;
use crate::submitter::Submitter;
use axum::http::HeaderMap;
use meldframe_activity::BatchSink;
use meldframe_checkpoints::RunSink;
use meldframe_host::{AcceptedKinds, MinVersions, Principal};
use meldframe_ratelimit::{Rate, RateLimiter};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Called with the principal and the file after a call wrote at least one op (the live transport wakes its
/// sockets with it).
pub type WriteHook = Box<dyn Fn(&Principal, &str) + Send + Sync>;

/// State of one router: every transport shares it, so there is one path to the submitter. Another crate (the
/// live WebSocket) builds on its checks and limits: `client_ok`, `principal`, `principal_ok`, `blocking`.
pub struct Shared {
    auth: Arc<dyn Authenticator>,
    pub(crate) submitter: Arc<dyn Submitter>,
    pub max_body: usize,
    pub body_timeout: Duration,
    pub(crate) ws_idle: Duration,
    pub ws_max_limited: u32,
    pub ws_send_timeout: Duration,
    /// Set at shutdown; the sockets of every transport watch it.
    pub shutdown: Shutdown,
    pub timeout: Duration,
    slots: Slots,
    /// Set once by a transport that wants to know about writes.
    pub on_write: OnceLock<WriteHook>,
    /// Set once by the server that keeps batch headers; without it `apply_commands` refuses a `note`.
    pub batches: OnceLock<Arc<dyn BatchSink>>,
    /// Set once by the server that keeps checkpoints: told after an agent's write, so a run start takes a row.
    pub runs: OnceLock<Arc<dyn RunSink>>,
    pub(crate) clients: RateLimiter,
    principals: RateLimiter,
    kinds: AcceptedKinds,
    min_versions: MinVersions,
    /// The per-principal budget as configured, for `whoami`.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub(crate) principal_rate: Rate,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared").finish_non_exhaustive()
    }
}

impl Shared {
    pub fn client_ok(&self, ip: &str) -> Result<(), Reply> {
        self.clients.check(ip).map_err(Reply::rate_limited)
    }

    /// The principal behind the bearer token of the request, without spending its budget (a connection is charged per
    /// frame). Every route resolves its principal here, so the client policy of the server is enforced once. A token
    /// that is not valid is `unauthenticated`; after that, in this order, a credential of a kind the server does not
    /// accept is `client_kind_refused`, and a kind with a minimum version whose request states no readable version,
    /// or one below it, is `client_too_old`. The kind is the credential's; the version is the request's claim.
    pub(crate) fn authenticate(&self, headers: &HeaderMap) -> Result<Principal, Reply> {
        let who = bearer(headers)
            .and_then(|t| self.auth.authenticate(t))
            .ok_or_else(Reply::unauthenticated)?;
        self.admit(&who, headers)?;
        Ok(who)
    }

    /// [`Shared::authenticate`] through the asynchronous seam, answering the whole [`Identity`] (slice 3b reads
    /// more of it than the principal). The same checks, in the same order; what an authenticator that cannot answer
    /// becomes is [`refusal`]. Nothing reaches it yet: `Shared` holds a synchronous authenticator, and the mapping
    /// is only unit tested until slice 2b changes the type of that field and of the helpers of the tests that build
    /// one.
    pub(crate) async fn identify(&self, headers: &HeaderMap) -> Result<Identity, Reply> {
        let token = bearer(headers).ok_or_else(Reply::unauthenticated)?;
        let identity = self
            .auth
            .authenticate_async(Credential::bearer(token))
            .await
            .map_err(refusal)?;
        self.admit(identity.principal(), headers)?;
        Ok(identity)
    }

    /// The server's policy on who the credential is: its kind of client must be accepted, and a kind with a minimum
    /// version must state one.
    fn admit(&self, who: &Principal, headers: &HeaderMap) -> Result<(), Reply> {
        let kind = who.client_kind();
        if !self.kinds.accepts(kind) {
            return Err(Reply::client_kind_refused(kind, self.kinds));
        }
        self.min_versions
            .check(kind, client_version(headers))
            .map_err(|why| Reply::client_too_old(kind, why))
    }

    /// The principal behind the request, with one call charged to its budget.
    pub fn principal(&self, headers: &HeaderMap) -> Result<Principal, Reply> {
        let who = self.authenticate(headers)?;
        self.principal_ok(&who)?;
        Ok(who)
    }

    /// [`Shared::principal`] through the asynchronous seam, beside it until the routes have moved (slice 2b).
    pub async fn principal_async(&self, headers: &HeaderMap) -> Result<Principal, Reply> {
        let who = self.identify(headers).await?.into_principal();
        self.principal_ok(&who)?;
        Ok(who)
    }

    /// Spend one call of the principal's budget.
    pub fn principal_ok(&self, who: &Principal) -> Result<(), Reply> {
        self.principal_wait(who, 1).map_err(Reply::rate_limited)
    }

    /// Spend `n` calls of the principal's budget; `Err` says how long until a call is available. Calls spent
    /// before one was refused stay spent.
    pub fn principal_wait(&self, who: &Principal, n: u32) -> Result<(), Duration> {
        let key = format!("{}\u{0}{}", who.workspace, who.actor);
        (0..n).try_for_each(|_| self.principals.check(&key))
    }

    /// Run `job` on the blocking pool under the call's slot and the time limit: every call of every transport
    /// (a write, a read) goes through here, so one set of limits covers them all.
    pub async fn blocking<T: Send + 'static>(
        &self,
        who: &Principal,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Reply> {
        let Some(slot) = self.slots.take(who) else {
            return Err(Reply::failure(&Failure::Unavailable(
                "too many calls in flight".into(),
            )));
        };
        let job = tokio::task::spawn_blocking(move || {
            let _slot = slot;
            job()
        });
        match tokio::time::timeout(self.timeout, job).await {
            Err(_) => Err(Reply::timeout()),
            Ok(Err(_)) => Err(Reply::internal()),
            Ok(Ok(done)) => Ok(done),
        }
    }
}

/// The state of a router: build it once, then give it to [`crate::routes`] and to any other transport's routes.
pub fn shared(
    auth: Arc<dyn Authenticator>,
    submitter: Arc<dyn Submitter>,
    config: Config,
) -> Arc<Shared> {
    Arc::new(Shared {
        auth,
        submitter,
        max_body: config.max_body,
        body_timeout: config.body_timeout,
        ws_idle: config.ws_idle,
        ws_max_limited: config.ws_max_limited,
        ws_send_timeout: config.ws_send_timeout,
        shutdown: config.shutdown,
        timeout: config.timeout,
        slots: Slots::new(config.max_in_flight, config.max_per_principal),
        on_write: OnceLock::new(),
        batches: OnceLock::new(),
        runs: OnceLock::new(),
        clients: RateLimiter::new(config.per_client, config.clock.clone()),
        principals: RateLimiter::new(config.per_principal, config.clock),
        kinds: config.client_kinds,
        min_versions: config.min_client_versions,
        principal_rate: config.per_principal,
    })
}
