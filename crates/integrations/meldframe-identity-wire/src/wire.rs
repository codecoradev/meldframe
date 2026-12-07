//! The assembly itself: [`wire`] builds every piece of sign-in and agent grants over one identity store and hands the
//! host what it needs, [`Wired`].

use crate::audit;
use crate::chain::Chain;
use crate::config::Config;
use axum::Router;
use meldframe_auth::{Authenticator, LiveGrants, PublicOrigin, RevocationBus, WallClock};
use meldframe_http::Shared;
use meldframe_http_agents::{BearerResolver, Entropy, Protected};
use meldframe_http_approvals::Approver;
use meldframe_http_grants::Grants;
use meldframe_http_oidc::{
    AuthLog, MemoryLog, OidcClient, RevokeWorker, SignInConfig, SignInRoutes, SignOutConfig,
    SignOutRoutes, SystemClock,
};
use meldframe_identity::{ID_ENTROPY, IdentityStore, MemoryIdentity};
use meldframe_identity_pg::PgIdentity;
use meldframe_store_pg::PgStore;
use std::fmt;
use std::sync::{Arc, Mutex};

/// Why the assembly cannot be made. The words are for the operator at start-up and repeat nothing that was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireError(String);

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

impl std::error::Error for WireError {}

fn wire_error(what: &str, why: impl fmt::Display) -> WireError {
    WireError(format!("{what}: {why}"))
}

/// What the host may add to the assembly.
#[derive(Default)]
pub struct Options {
    /// The table of development tokens of a development build: a bearer token that is in it is that principal, and one
    /// that is not goes on to be judged as an agent's access token. `None` in every release build.
    pub dev: Option<Arc<dyn Authenticator>>,
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options")
            .field("dev", &self.dev.is_some())
            .finish()
    }
}

type Mount = Box<dyn Fn(Arc<Shared>) -> Router + Send + Sync>;
type Start = Box<dyn Fn() + Send + Sync>;

/// What the host gets: the authenticator to give the server's state, the routes to merge into its router and the
/// tasks to spawn. The identity store behind them is not in the type, so the host does not care whether it is Postgres
/// or memory.
pub struct Wired {
    auth: Arc<dyn Authenticator>,
    origin: PublicOrigin,
    protected: Protected,
    mount: Mount,
    start: Start,
}

impl fmt::Debug for Wired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Wired").finish_non_exhaustive()
    }
}

impl Wired {
    /// The authenticator of the server's state (`meldframe_http::shared`): cookie, bearer token and, if the options
    /// held one, development token, with the one revocation bus its sockets read.
    pub fn authenticator(&self) -> Arc<dyn Authenticator> {
        self.auth.clone()
    }

    /// The origin the pages and the API are served from: give it to `meldframe_http::Config::public_origin`, which is
    /// what makes a session cookie a credential at all.
    pub fn origin(&self) -> &PublicOrigin {
        &self.origin
    }

    /// The protected resource (`/mcp`), for its metadata route and its challenge.
    pub fn protected(&self) -> &Protected {
        &self.protected
    }

    /// The routes, over the state `shared` of the server's router: sign-in (`/v1/auth/login`, the callback and
    /// `/v1/session`), sign-out and back-channel logout, the person's grants and the person's approvals.
    pub fn routes(&self, shared: Arc<Shared>) -> Router {
        (self.mount)(shared)
    }

    /// Spawns the janitor (a pass at once and then one an hour) and the revoke worker on the current runtime. Call it
    /// once, inside the runtime that serves.
    pub fn spawn(&self) {
        (self.start)();
    }
}

/// Keeps the handle of a task that is meant to run as long as the process: if it ends (it only can by a panic, the
/// runtime's shutdown aside) the operator reads one line. The task is not restarted: a janitor or a worker that panicked
/// would panic again on the same row, and a loop of restarts hides it.
fn watch(name: &'static str, handle: tokio::task::JoinHandle<()>) {
    tokio::spawn(async move {
        match handle.await {
            Err(e) if e.is_panic() => {
                eprintln!("meldframe-identity-wire: {name} panicked and has stopped");
            }
            Err(_) => {}
            Ok(()) => eprintln!("meldframe-identity-wire: {name} ended"),
        }
    });
}

fn entropy() -> Entropy {
    Arc::new(|| {
        let mut bytes = [0u8; ID_ENTROPY];
        // An operating system that cannot give random bytes cannot make an id: the call that asked fails as unavailable.
        getrandom::fill(&mut bytes).expect("the operating system gives random bytes");
        bytes
    })
}

/// The routes that need only the configuration, the store and the log: built once by [`wire`] and, over a store of
/// nothing, by [`check`], so the one function says what a configuration can and cannot make.
struct Pages<S> {
    client: OidcClient,
    routes: SignInRoutes<S>,
    signout: SignOutRoutes<S>,
    wall: WallClock,
}

fn pages<S>(
    config: &Config,
    bus: Arc<RevocationBus>,
    store: Arc<Mutex<S>>,
    log: Arc<dyn AuthLog>,
) -> Result<Pages<S>, WireError>
where
    S: IdentityStore + Send + Sync + 'static,
{
    let client = OidcClient::new(config.oidc.clone(), Arc::new(SystemClock))
        .map_err(|e| wire_error("the OIDC client", e))?;
    let mut signin = SignInConfig::new(config.origin.clone(), config.signup);
    signin.bus = Some(bus);
    let wall = signin.wall_clock.clone();
    let routes = SignInRoutes::new(signin, client.clone(), store, log)
        .map_err(|e| wire_error("the sign-in routes", e))?;
    let signout = SignOutRoutes::new(&routes, SignOutConfig::default())
        .map_err(|e| wire_error("the sign-out routes", e))?;
    Ok(Pages {
        client,
        routes,
        signout,
        wall,
    })
}

/// Whether `config` can be wired, without touching a database: the client and the routes are built over a store of
/// nothing and dropped. The host calls it before it opens its own store, so a configuration that [`wire`] would refuse
/// is refused before anything is connected or migrated.
pub fn check(config: &Config) -> Result<(), WireError> {
    let store = Arc::new(Mutex::new(MemoryIdentity::new()));
    pages(
        config,
        Arc::new(RevocationBus::new()),
        store,
        Arc::new(MemoryLog::new()),
    )
    .map(drop)
}

/// The assembly over a store of people in memory (a server with no database: people, sessions and grants go with the
/// process).
pub fn wire_memory(
    config: Config,
    approver: Arc<dyn Approver>,
    options: Options,
) -> Result<Wired, WireError> {
    let store = Arc::new(Mutex::new(MemoryIdentity::new()));
    wire(config, store, Arc::new(MemoryLog::new()), approver, options)
}

/// The assembly over the identity tables of `store` (the database of the files; the migrations are its own).
pub fn wire_postgres(
    config: Config,
    store: PgStore,
    approver: Arc<dyn Approver>,
    options: Options,
) -> Result<Wired, WireError> {
    let identity = PgIdentity::new(store);
    let log: Arc<dyn AuthLog> = Arc::new(identity.clone());
    wire(
        config,
        Arc::new(Mutex::new(identity)),
        log,
        approver,
        options,
    )
}

/// The assembly over any identity store and auth log. `approver` is the server's approvals: a grant that ends denies
/// the approvals its agent still has open.
pub fn wire<S>(
    config: Config,
    store: Arc<Mutex<S>>,
    log: Arc<dyn AuthLog>,
    approver: Arc<dyn Approver>,
    options: Options,
) -> Result<Wired, WireError>
where
    S: IdentityStore + Send + Sync + 'static,
{
    // One bus: a session ended by a sign-out, a back-channel call or a sign-in that replaces it, and a grant ended by a
    // person, close the sockets through the one bus the server's sockets read.
    let bus = Arc::new(RevocationBus::new());
    let live = Arc::new(LiveGrants::new(bus.clone()));
    let Pages {
        client,
        routes,
        signout,
        wall,
    } = pages(&config, bus.clone(), store.clone(), log.clone())?;
    let janitor = routes.janitor();

    let resolver = BearerResolver::new(
        client.clone(),
        &config.protected,
        store.clone(),
        wall.clone(),
        entropy(),
    )
    .bound(live.clone());
    let worker =
        Arc::new(RevokeWorker::new(store.clone(), client, wall.clone()).logged(log.clone()));
    let grants = Arc::new(
        Grants::new(store, wall, entropy(), live)
            .audited(audit::audit(log))
            .on_ended(audit::on_ended(approver.clone()))
            .on_revoke_queued(worker.waker()),
    );

    let auth: Arc<dyn Authenticator> = Arc::new(Chain {
        sessions: routes.authenticator(),
        agents: Arc::new(resolver),
        dev: options.dev,
        bus,
    });
    let pages = routes.router().merge(signout.router());
    let mount: Mount = Box::new(move |shared: Arc<Shared>| {
        pages
            .clone()
            .merge(meldframe_http_grants::router(
                shared.clone(),
                grants.clone(),
            ))
            .merge(meldframe_http_approvals::routes(shared, approver.clone()))
    });
    let start: Start = Box::new(move || {
        watch("the janitor", tokio::spawn(janitor.clone().run()));
        watch("the revoke worker", worker.clone().spawn());
    });
    Ok(Wired {
        auth,
        origin: config.origin,
        protected: config.protected,
        mount,
        start,
    })
}
