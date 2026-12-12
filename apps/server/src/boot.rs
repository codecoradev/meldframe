//! Start: the credentials, the state, the router, and the listener that runs until a signal. `main.rs` reads the
//! environment, [`plan`] makes every refusal the environment can make (before a database is connected), this opens the
//! sockets.

use crate::access::{self, Access, Decided};
use crate::dev::Dev;
use crate::routes::{self, Parts, Policies, Stores};
use crate::web;
use meldframe_http::{CappedListener, Config, Shutdown, serve_with_shutdown};
use meldframe_http_observe::{Metrics, PrincipalKind, Snapshot, Source};
use meldframe_identity_wire::Config as SignIn;
use meldframe_principal::Kind;
use meldframe_server::signals::{Signals, drive};
use meldframe_server::{Backing, Server, Settings, SharedServer};
use std::net::SocketAddr;
use std::sync::Arc;

/// A connection whose request headers are not complete within this time is closed (issue 170).
const HEADER_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// What `main` read from the environment before anything was opened.
pub(crate) struct Env {
    pub(crate) settings: Settings,
    pub(crate) sign_in: Option<SignIn>,
    pub(crate) dev: Dev,
    pub(crate) trusted: Vec<std::net::IpAddr>,
    /// The value of `MELDFRAME_WEB_DIR` as it was set (checked in [`plan`]).
    pub(crate) web: Option<std::ffi::OsString>,
}

/// What start decided before it opened anything: the address, the credentials and the assets directory.
pub(crate) struct Plan {
    pub(crate) settings: Settings,
    addr: SocketAddr,
    decided: Decided,
    trusted: Vec<std::net::IpAddr>,
    /// The editor's build, when the server serves pages.
    site: Option<meldframe_http_web::Site>,
    #[cfg(feature = "assets")]
    disk: crate::assets_dir::Disk,
}

/// Every refusal that the environment, the address and the profile can make: the address does not parse, a release
/// profile has development tokens, a public address would carry them in the clear, no way to sign in, a configuration
/// the assembly refuses, an assets directory a release build does not have. None of them has touched a database, which
/// is the point: `main` calls this before it connects and migrates, so a misconfigured host stops with nothing changed.
pub(crate) fn plan(listen: &str, env: Env) -> Result<Plan, Box<dyn std::error::Error>> {
    let addr: SocketAddr = listen.parse()?;
    // The origins of a browser-based MCP client: a bad list is an error at start naming the variable, not a silent no-op.
    #[cfg(feature = "mcp")]
    if let Err(why) = meldframe_http::mcp::McpCors::parse(
        &std::env::var("MELDFRAME_MCP_CORS_ORIGINS").unwrap_or_default(),
    ) {
        return Err(format!("MELDFRAME_MCP_CORS_ORIGINS: {why}").into());
    }
    let Env {
        settings,
        sign_in,
        dev,
        trusted,
        web,
    } = env;
    // The scheme of the public origin says whether the pages are served over https (HSTS), directly or behind a proxy.
    let https = sign_in.as_ref().is_some_and(|c| c.origin.is_secure());
    // A release build keeps the assets under an explicit directory and refuses development tokens.
    let release = !cfg!(debug_assertions);
    let decided = access::decide(sign_in, &dev, addr, release)?;
    // The directory is checked now, so a bad one is an error at start and not a 503 on the first upload.
    #[cfg(feature = "assets")]
    let disk = crate::assets_dir::Disk::open(release)?;
    // The editor's directory, for the same reason: a missing build is an error at start and not a 404 on the first visit.
    let site = web::open(web, https)?;
    if let Some(site) = &site {
        println!("editor in {}", site.root().display());
    }
    Ok(Plan {
        settings,
        addr,
        decided,
        trusted,
        site,
        #[cfg(feature = "assets")]
        disk,
    })
}

/// Serves on the address of `plan` until a signal, and says how many connections were left open when it stopped.
pub(crate) fn serve(
    plan: Plan,
    server: Server,
    backing: &Backing,
) -> Result<usize, Box<dyn std::error::Error>> {
    let Plan {
        settings,
        addr,
        decided,
        trusted,
        site,
        #[cfg(feature = "assets")]
        disk,
    } = plan;
    // The assets count against the storage limit of their workspace, in the gate and in the upload route.
    #[cfg(feature = "assets")]
    let server = disk.charge(server);
    let policies = Policies::of(server.registry());
    // `shared` outlives `block_on`: the last reference to a PgStore runtime must not drop inside one.
    let shared = Arc::new(SharedServer::new(server));
    // A grant that ends denies the approvals of its agent, which the shared server holds.
    let Access { auth, wired } = access::assemble(decided, backing, shared.clone())?;
    // Set by the first signal: the accept loop stops and every WebSocket is told to go away (code 1001).
    let shutdown = Shutdown::new();
    let config = Config {
        ws_idle: std::time::Duration::from_secs(settings.ws_idle_secs),
        shutdown: shutdown.clone(),
        client_kinds: settings.client_kinds,
        min_client_versions: settings.min_client_versions,
        // The origin makes a session cookie a credential at all, and a `POST` must come from it.
        public_origin: wired.as_ref().map(|w| w.origin().clone()),
        ..Config::default()
    };
    let clock = config.clock.clone();
    // One state for every transport: one authenticator, one set of limits, one path to the submitter.
    let state = meldframe_http::shared(auth, shared.clone(), config);
    // Who each request came from, for the access log: the principal's kind, never its name.
    let _ = state.on_identified.set(Box::new(|who| {
        meldframe_http_observe::note_principal(match who.kind() {
            Kind::Person => PrincipalKind::Person,
            Kind::Agent => PrincipalKind::Agent,
        });
    }));
    let extra = match &wired {
        Some(w) => w.routes(state.clone()),
        None => axum::Router::new(),
    };
    #[cfg(feature = "mcp")]
    let protected = wired.as_ref().map(|w| w.protected().clone());
    let (app, timer) = routes::build(Parts {
        state,
        shared: shared.clone(),
        clock,
        stores: Stores::of(backing),
        policies,
        extra,
        #[cfg(feature = "assets")]
        disk,
        #[cfg(feature = "mcp")]
        protected,
    });
    // The editor is what no route took, so it goes on last.
    let app = match &site {
        Some(site) => web::mount(app, site),
        None => app,
    };
    // The access log and the request counters go around everything, the site included, so they go on after it is mounted.
    let metrics = Arc::new(Metrics::new());
    let app = meldframe_http_observe::apply(app, metrics.clone());
    // What only the server knows, read when the counters are scraped (never on a request's path).
    // A weak reference: the counters' task must not be what keeps the state alive past the end of `block_on` (see below).
    let source: Source = {
        let shared = Arc::downgrade(&shared);
        Arc::new(move || {
            shared.upgrade().map_or_else(Snapshot::default, |shared| {
                shared.with_server(|s| Snapshot {
                    live_streams: s.live_stream_count() as u64,
                    ops_applied: s.ops_applied(),
                    approvals_pending: s.pending_approval_count() as u64,
                    open_rooms: s.open_room_count() as u64,
                })
            })
        })
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let served = rt.block_on(async {
        // Installed before the listener, so a signal during start is held and not lost.
        let mut signals = Signals::install()?;
        let listener = tokio::net::TcpListener::bind(addr).await?;
        // The counters have their own listener, on loopback, and only when asked for. It is bound before anything is
        // announced, so a port that is taken stops the start with nothing printed as listening.
        let counters = match settings.metrics_listen {
            Some(wanted) => Some(tokio::net::TcpListener::bind(wanted).await.map_err(|e| {
                std::io::Error::new(e.kind(), format!("MELDFRAME_METRICS_LISTEN {wanted}: {e}"))
            })?),
            None => None,
        };
        // The address that was bound: a port of 0 is the one the system gave.
        println!("listening on {}", listener.local_addr()?);
        println!("{}", settings.summary());
        if let Some(counters) = counters {
            println!("metrics on {}", counters.local_addr()?);
            tokio::spawn(meldframe_http_observe::run(counters, metrics, source));
        }
        // Heartbeats and the reaping of silent live clients (ADR-0009), the janitor and the revoke worker run here.
        tokio::spawn(timer.run());
        if let Some(w) = &wired {
            w.spawn();
        }
        let listener = CappedListener::new(
            listener,
            settings.max_connections,
            settings.max_connections_per_client,
        );
        let grace = std::time::Duration::from_secs(settings.shutdown_secs);
        tokio::spawn(drive(
            async move || signals.next().await,
            shutdown.clone(),
            move || {
                println!(
                    "shutting down: no new connections, up to {} s for the rest",
                    grace.as_secs()
                );
            },
            || {
                eprintln!("second signal: leaving now");
                std::process::exit(1);
            },
        ));
        let open =
            serve_with_shutdown(listener, app, HEADER_READ_TIMEOUT, trusted, shutdown, grace).await;
        Ok::<usize, std::io::Error>(open)
    });
    // Both after block_on: see above. A task that is still running holds the state, so the last reference may not drop
    // here; the caller ends the process.
    drop(shared);
    rt.shutdown_timeout(std::time::Duration::from_secs(1));
    Ok(served?)
}
