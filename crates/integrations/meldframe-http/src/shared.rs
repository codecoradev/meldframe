//! The state of one router: every transport shares it, so there is one path to the submitter and one set
//! of limits.

use crate::auth::{
    AuthError, Authenticator, Identity, PublicOrigin, Via, WallClock, client_version, credential,
    refusal,
};
use crate::config::Config;
use crate::reply::{Failure, Reply};
use crate::shutdown::Shutdown;
use crate::slots::Slots;
use crate::submitter::Submitter;
use axum::http::{HeaderMap, Method};
use meldframe_activity::BatchSink;
use meldframe_activity::checkpoints::RunSink;
use meldframe_host::{AcceptedKinds, MinVersions, Principal};
use meldframe_ratelimit::{Rate, RateLimiter};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Called with the principal and the file after a call wrote at least one op (the live transport wakes its
/// sockets with it).
pub type WriteHook = Box<dyn Fn(&Principal, &str) + Send + Sync>;

/// Called with the principal each time a credential is resolved, before the client policy is applied (so a credential
/// of a kind the server refuses is told too). The server's access log uses it to name the kind of the caller; it must
/// not block and must not keep the principal.
pub type IdentifiedHook = Box<dyn Fn(&Principal) + Send + Sync>;

/// State of one router: every transport shares it, so there is one path to the submitter. Another crate (the
/// live WebSocket) builds on its checks and limits: `client_ok`, `caller`, `principal_ok`, `blocking`.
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
    /// Set once by a host that wants to know who each request came from (the access log).
    pub on_identified: OnceLock<IdentifiedHook>,
    /// Set once by the server that keeps batch headers; without it `apply_commands` refuses a `note`.
    pub batches: OnceLock<Arc<dyn BatchSink>>,
    /// Set once by the server that keeps checkpoints: told after an agent's write, so a run start takes a row.
    pub runs: OnceLock<Arc<dyn RunSink>>,
    pub(crate) clients: RateLimiter,
    principals: RateLimiter,
    kinds: AcceptedKinds,
    min_versions: MinVersions,
    public_origin: Option<PublicOrigin>,
    wall_clock: WallClock,
    pub(crate) session_poll: Duration,
    pub(crate) session_recheck: Duration,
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

    /// The identity behind the credential of the request, without spending its budget (a connection is charged per
    /// frame): what the `/v1/ws` upgrade resolves a caller with, and what [`Shared::principal`] is made of (slice 3b
    /// reads more of the [`Identity`] than the principal). Every route resolves it here, so the client policy of the
    /// server is enforced once. The credential is read by [`credential`]: the bearer token of an `Authorization`
    /// header, or, where `via` allows it, the session cookie, which a request that is not a GET or a HEAD, or that
    /// asks to upgrade, must bring from the page of the server (`origin_not_allowed`, 403, before the authenticator is
    /// asked). The authenticator is waited for, wherever it is, for at most [`Shared::timeout`] (the call's time
    /// limit): one that has not answered by then is `unavailable` like one that says it cannot. A credential that is
    /// not valid, or not there, is `unauthenticated`; an authenticator that cannot answer is `unavailable`, see
    /// [`refusal`]; after that, in this order, a credential of a kind the server does not accept is
    /// `client_kind_refused`, and a kind with a minimum version whose request states no readable version, or one
    /// below it, is `client_too_old`. The kind is the credential's; the version is the request's claim.
    pub(crate) async fn identify(
        &self,
        via: Via<'_>,
        headers: &HeaderMap,
    ) -> Result<Identity, Reply> {
        let credential = credential(self.public_origin.as_ref(), via, headers)?;
        let asked = self.auth.authenticate(credential);
        let answer = match tokio::time::timeout(self.timeout, asked).await {
            Ok(answer) => answer,
            // The future is dropped here, which the seam asks every authenticator to survive.
            Err(_) => Err(AuthError::Unavailable(
                "the authenticator did not answer within the call's time limit".into(),
            )),
        };
        let identity = answer.map_err(refusal)?;
        if let Some(told) = self.on_identified.get() {
            told(identity.principal());
        }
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

    /// The principal behind the request, with one call charged to its budget. Private on purpose: a route asks
    /// [`Shared::caller`] or [`Shared::page_caller`], so the per-address check always comes first. See
    /// [`Shared::identify`] for what it answers when there is no principal.
    async fn principal(&self, via: Via<'_>, headers: &HeaderMap) -> Result<Principal, Reply> {
        Ok(self.charged(via, headers).await?.into_principal())
    }

    /// [`Shared::identify`], and one call charged to the principal's budget.
    async fn charged(&self, via: Via<'_>, headers: &HeaderMap) -> Result<Identity, Reply> {
        let identity = self.identify(via, headers).await?;
        self.principal_ok(identity.principal())?;
        Ok(identity)
    }

    /// The authenticator the routes ask: the sockets ask it whether a session is still current.
    pub(crate) fn auth(&self) -> &dyn Authenticator {
        &*self.auth
    }

    /// The wall clock, in milliseconds since the Unix epoch.
    pub(crate) fn wall_ms(&self) -> u64 {
        (self.wall_clock)()
    }

    /// What a route does first with a request in hand, and the one way for it to get a principal: the per-address
    /// check of `ip` (see [`crate::peer`]), then the bearer token of the `Authorization` header, then one call charged
    /// to the principal's budget. A refusal by the address bucket spends no budget of the principal. A session cookie
    /// is no credential here, from any page, and is never handed to the authenticator: a route that takes one asks
    /// [`Shared::page_caller`], so a route that does not (`/mcp`) refuses a cookie by default. A route that spends no
    /// budget on the caller, the `/v1/ws` upgrade, asks `identify` instead.
    pub async fn caller(&self, ip: &str, headers: &HeaderMap) -> Result<Principal, Reply> {
        self.client_ok(ip)?;
        self.principal(Via::BearerOnly, headers).await
    }

    /// [`Shared::caller`] for a route a page of the server may call: the credential is the bearer token or, with no
    /// `Authorization` header and a configured [`PublicOrigin`], the session cookie, which `method` decides whether to
    /// hold to the `Origin` rule.
    pub async fn page_caller(
        &self,
        ip: &str,
        method: &Method,
        headers: &HeaderMap,
    ) -> Result<Principal, Reply> {
        self.client_ok(ip)?;
        self.principal(Via::Any(method), headers).await
    }

    /// [`Shared::page_caller`] for a socket, which keeps the whole identity: the sign-in session or the expiry of the
    /// token that opened it end the socket (see `crate::bound::Binding`, which reads them from it).
    pub(crate) async fn page_identity(
        &self,
        ip: &str,
        method: &Method,
        headers: &HeaderMap,
    ) -> Result<Identity, Reply> {
        self.client_ok(ip)?;
        self.charged(Via::Any(method), headers).await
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
        on_identified: OnceLock::new(),
        batches: OnceLock::new(),
        runs: OnceLock::new(),
        clients: RateLimiter::new(config.per_client, config.clock.clone()),
        principals: RateLimiter::new(config.per_principal, config.clock),
        kinds: config.client_kinds,
        min_versions: config.min_client_versions,
        public_origin: config.public_origin,
        wall_clock: config.wall_clock,
        session_poll: config.session_poll,
        session_recheck: config.session_recheck,
        principal_rate: config.per_principal,
    })
}
