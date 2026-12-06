#[cfg(feature = "capture")]
use meldframe_app_export_model::raster::{CAPTURE_MAX_BYTES, EXPORT_MAX_PIXELS};
use meldframe_http::live::LiveConfig;
use meldframe_http::{
    CappedListener, Config, DEV_PERSONS_VAR, DevPersons, DevTokens, Shutdown, check_dev_listen,
    check_dev_tokens_allowed, dev_tokens_warning, serve_with_shutdown,
};
use meldframe_server::signals::{Signals, drive};
use meldframe_server::{Backing, Server, Settings, SharedServer, TOUCH_WINDOW_MS};
use std::net::SocketAddr;
use std::sync::Arc;

/// A connection whose request headers are not complete within this time is closed (issue 170).
const HEADER_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The capture relay's limits: images of at most `CAPTURE_MAX_BYTES` (4 MiB, about 5.5 MiB as base64) and
/// `EXPORT_MAX_PIXELS` (16 million pixels), 20 seconds for the editor to answer. The two image limits are the app layer's
/// constants (`meldframe-app-export-model`), read here and not written again, so an export and a capture of one node agree.
#[cfg(feature = "capture")]
const CAPTURE: capture::Config = capture::Config {
    max_bytes: CAPTURE_MAX_BYTES as usize,
    max_pixels: EXPORT_MAX_PIXELS,
    timeout_ms: 20_000,
    max_pending: 64,
    max_pending_per_client: 4,
    max_clients: 256,
    max_pending_per_workspace: 16,
    max_pending_per_principal: 4,
    max_clients_per_workspace: 32,
};

fn main() {
    // `admin ...` is a command, not a server (ADR-0022, slice 12): it runs and exits before anything else is read.
    if let Some(code) = meldframe_http_oidc::admin::from_args(&std::env::args().collect::<Vec<_>>())
    {
        std::process::exit(code);
    }
    // Serve only when asked, and read secrets from the environment, never from argv. Postgres (and its
    // migrations) is touched only when serving: DATABASE_URL set, else memory.
    let listen = std::env::var("MELDFRAME_LISTEN").ok();
    // The limits an operator may set (docs/operations.md): a bad value stops the start, serving or not.
    let settings = Settings::from_env().unwrap_or_else(|e| fail(&e));
    // Which development tokens are people (ADR-0022, slice 14): read before anything is opened, so a bad list fails
    // before any side effect, serving or not.
    let persons = dev_persons_from_env().unwrap_or_else(|e| fail(&e));
    // `/mcp` as an OAuth protected resource (ADR-0022, slice 15b): a half or a bad configuration stops the start.
    #[cfg(feature = "mcp")]
    let protected = meldframe_http_agents::Protected::from_env().unwrap_or_else(|e| fail(&e));
    let backing = if listen.is_some() {
        Backing::from_env_sized(settings.db_pool).unwrap_or_else(|e| fail(&e))
    } else {
        Backing::memory()
    };
    // Kept to end the Postgres pool when the server has stopped; a clone shares the pool.
    let closer = backing.clone();
    // The critique lists live where the files do.
    #[cfg(feature = "design-review")]
    let reviews = backing.reviews();
    #[cfg(feature = "activity")]
    let batches = backing.batches();
    #[cfg(feature = "checkpoints")]
    let checkpoints = backing.checkpoints();
    // `with_live` resets the touch hints, so it comes first.
    let server = Server::assemble_in(Vec::new(), backing)
        .with_live(settings.live_config(), settings.live_max_streams)
        .with_touch_hints(TOUCH_WINDOW_MS);
    for module in server.registry().module_names() {
        println!("module {module}");
    }
    for tool in server.registry().agent_tools() {
        println!("tool {} ({})", tool.name, tool.tier.as_str());
    }
    if let Some(listen) = listen {
        let served = serve(
            &listen,
            server,
            &settings,
            &persons,
            #[cfg(feature = "mcp")]
            protected,
            #[cfg(feature = "design-review")]
            reviews,
            #[cfg(feature = "activity")]
            batches,
            #[cfg(feature = "checkpoints")]
            checkpoints,
        );
        match served {
            Err(e) => fail(&e),
            // Stopped by a signal. The process ends here, with the pool closed first and nothing dropped by hand: a
            // connection that was not given up in time must not make a destructor run inside the runtime.
            Ok(open) => {
                closer.close();
                match open {
                    0 => println!("stopped: every connection ended"),
                    n => println!("stopped: {n} connection(s) still open were left"),
                }
                std::process::exit(0);
            }
        }
    }
}

fn fail(e: &dyn std::fmt::Display) -> ! {
    eprintln!("meldframe-server: {e}");
    std::process::exit(1);
}

/// The actors whose development tokens are people, from `MELDFRAME_REVIEWERS`: unset means none, and a value that is
/// not text or does not parse is an error that names the variable and repeats no entry.
fn dev_persons_from_env() -> Result<DevPersons, String> {
    match std::env::var(DEV_PERSONS_VAR) {
        Err(std::env::VarError::NotPresent) => Ok(DevPersons::default()),
        Err(std::env::VarError::NotUnicode(_)) => {
            Err(format!("{DEV_PERSONS_VAR} is not valid text"))
        }
        Ok(spec) => DevPersons::parse(&spec).map_err(|e| format!("{DEV_PERSONS_VAR}: {e}")),
    }
}

// One argument for each store a cargo feature adds, plus the principal settings: a struct would only rename them.
#[allow(clippy::too_many_arguments)]
fn serve(
    listen: &str,
    server: Server,
    settings: &Settings,
    persons: &DevPersons,
    #[cfg(feature = "mcp")] protected: Option<meldframe_http_agents::Protected>,
    #[cfg(feature = "design-review")] reviews: Arc<dyn design_review::ReviewStore>,
    #[cfg(feature = "activity")] batches: Arc<dyn activity_store::BatchStore>,
    #[cfg(feature = "checkpoints")] checkpoints: Arc<dyn checkpoint_store::CheckpointStore>,
) -> Result<usize, Box<dyn std::error::Error>> {
    let addr: SocketAddr = listen.parse()?;
    // Gatehouse (M2) replaces this adapter; until then only development tokens exist.
    let release = !cfg!(debug_assertions);
    let allow = std::env::var("MELDFRAME_ALLOW_DEV_TOKENS").ok();
    check_dev_tokens_allowed(release, allow.as_deref())?;
    check_dev_listen(
        addr,
        std::env::var("MELDFRAME_ALLOW_DEV_PUBLIC").ok().as_deref(),
    )?;
    if let Some(warning) = dev_tokens_warning(release, allow.as_deref()) {
        eprintln!("{warning}");
    }
    let spec = std::env::var("MELDFRAME_DEV_TOKENS").map_err(
        |_| "set MELDFRAME_DEV_TOKENS to token:workspace:actor entries, comma separated",
    )?;
    // The assets count against the storage limit of their workspace, in the gate and in the upload route.
    #[cfg(feature = "assets")]
    let (blobs, usage) = open_assets(release)?;
    #[cfg(feature = "assets")]
    let server = {
        let held = usage.clone();
        server.with_extra_storage(move |ws| held.used(ws).unwrap_or(0))
    };
    // What the registry says for each tool, read once and handed to its route as a check that asks the caller's
    // principal on every call (ADR-0022, slice 15a): a person's `Ask` is `Auto`, a tier outside an agent's cap is
    // `Deny`, and a tool the registry does not have is `Deny`.
    #[cfg(feature = "capture")]
    let capture_policy = meldframe_http_agents::tool_check(server.registry(), "capture");
    #[cfg(feature = "assets")]
    let upload_policy = meldframe_http_agents::tool_check(server.registry(), assets::UPLOAD_TOOL);
    #[cfg(feature = "design-review")]
    let review_policy = meldframe_http_agents::tool_check(server.registry(), design_review::TOOL);
    #[cfg(feature = "activity")]
    let batches_policy = meldframe_http::activity::policies(server.registry());
    #[cfg(feature = "checkpoints")]
    let (create_policy, state_policy) = (
        meldframe_http_agents::tool_check(
            server.registry(),
            meldframe_http::checkpoints::CREATE_TOOL,
        ),
        meldframe_http_agents::tool_check(
            server.registry(),
            meldframe_http::checkpoints::STATE_TOOL,
        ),
    );
    #[cfg(feature = "export")]
    let export_policy = meldframe_http_agents::tool_check(server.registry(), export::TOOL);
    #[cfg(feature = "variables-import")]
    let import_policy =
        meldframe_http_agents::tool_check(server.registry(), variables_import::TOOL);
    #[cfg(feature = "html-import")]
    let html_import_policy =
        meldframe_http_agents::tool_check(server.registry(), html_import::TOOL);
    // `shared` outlives `block_on`: the last reference to a PgStore runtime must not drop inside one.
    let shared = Arc::new(SharedServer::new(server));
    let mut tokens = DevTokens::parse(&spec)?;
    // The kind of a development token is server configuration: `token=kind` entries, never a claim of the caller.
    if let Ok(kinds) = std::env::var("MELDFRAME_DEV_TOKEN_KINDS") {
        tokens = tokens
            .with_kinds(&kinds)
            .map_err(|e| format!("MELDFRAME_DEV_TOKEN_KINDS: {e}"))?;
    }
    // Which tokens are people is configuration too (ADR-0022, slice 14): the one place a development token is given
    // the kind `Person`, so the review setter and the checkpoint routes, which read the kind, have someone to say yes
    // to. It is independent of the client kind above.
    let tokens = tokens.with_persons(persons);
    if !persons.is_empty() && tokens.person_count() == 0 {
        eprintln!(
            "WARNING: {DEV_PERSONS_VAR} names no actor of MELDFRAME_DEV_TOKENS: no development token is a person, so nobody may review a batch or make a checkpoint"
        );
    }
    let auth = Arc::new(tokens);
    // Set by the first signal: the accept loop stops and every WebSocket is told to go away (code 1001).
    let shutdown = Shutdown::new();
    let config = Config {
        ws_idle: std::time::Duration::from_secs(settings.ws_idle_secs),
        shutdown: shutdown.clone(),
        client_kinds: settings.client_kinds,
        min_client_versions: settings.min_client_versions,
        ..Config::default()
    };
    let clock = config.clock.clone();
    // One state for every transport: one authenticator, one set of limits, one path to the submitter.
    let state = meldframe_http::shared(auth, shared.clone(), config);
    #[cfg(feature = "capture")]
    let cap = meldframe_http::capture::Capture::new(
        state.clone(),
        shared.clone(),
        shared.clone(),
        clock.clone(),
        CAPTURE,
        meldframe_http::capture::Options {
            policy: capture_policy,
            ..Default::default()
        },
    );
    #[allow(unused_mut, reason = "only the capture feature sets the hook")]
    let mut live_config = LiveConfig::default();
    #[cfg(feature = "capture")]
    {
        live_config.hook = Some(cap.hook());
    }
    let (live, timer) =
        meldframe_http::live::routes(state.clone(), shared.clone(), live_config, clock);
    // Liveness for scripts: no token, no data (tools/dev-smoke.sh waits on it).
    let health = axum::Router::new().route(
        "/v1/health",
        axum::routing::get(|| async { r#"{"status":"ok"}"# }),
    );
    #[allow(unused_mut, reason = "only the capture feature adds a route")]
    let mut app = meldframe_http::routes(state.clone())
        .merge(live)
        .merge(health)
        .merge(meldframe_http::snapshot::routes(
            state.clone(),
            shared.clone(),
        ));
    #[cfg(feature = "capture")]
    {
        app = app.merge(cap.routes());
    }
    // The tools of other crates, served by MCP besides its own.
    #[cfg(feature = "mcp")]
    #[allow(unused_mut, reason = "only the features that add a tool push to it")]
    let mut extra_tools: Vec<Arc<dyn meldframe_http::mcp::Extra>> = Vec::new();
    // The batch headers, the `note` of apply_commands, the live frame and the list route (ADR-0021).
    #[cfg(feature = "activity")]
    {
        let live = shared.clone();
        let publish: meldframe_http::activity::Publish =
            Arc::new(move |w: &_, f: &_, m| live.publish_with_headroom(w, f, m));
        // The checkpoints, the run starts of agents and the routes of a person (ADR-0023); only a person may make one.
        #[cfg(feature = "checkpoints")]
        {
            let gate = meldframe_http::checkpoints::Gate {
                policy: create_policy,
                state_policy,
                publish: publish.clone(),
                past: shared.clone(),
            };
            let reader = shared.clone();
            app = app.merge(meldframe_http::checkpoints::install(
                &state,
                checkpoints,
                reader,
                gate,
            ));
        }
        app = app.merge(meldframe_http::activity::install(
            &state,
            batches,
            shared.clone(),
            publish,
            (&mut extra_tools, batches_policy),
        ));
    }
    #[cfg(feature = "capture")]
    extra_tools.push(cap.tool());
    #[cfg(feature = "assets")]
    {
        let ops = shared.clone();
        let assets = meldframe_http::assets::Assets::new(
            state.clone(),
            blobs,
            usage,
            Arc::new(move |ws| ops.ops_storage(ws)),
            meldframe_http::assets::Options {
                policy: upload_policy,
                ..Default::default()
            },
        );
        app = app.merge(assets.routes());
        extra_tools.push(assets.tool());
    }
    #[cfg(feature = "design-review")]
    extra_tools.push(meldframe_http::review::tool(
        state.clone(),
        shared.clone(),
        reviews,
        // A list is a Read of the one tool, which is registered as a Change.
        meldframe_http::check_of(
            meldframe_module::RiskTier::Read,
            Some(meldframe_module::default_policy(
                meldframe_module::RiskTier::Read,
            )),
        ),
        review_policy,
    ));
    #[cfg(feature = "export")]
    extra_tools.push(meldframe_http::export::tool(
        state.clone(),
        shared.clone(),
        export_policy,
    ));
    #[cfg(feature = "variables-import")]
    extra_tools.push(meldframe_http::variables_import::tool(
        state.clone(),
        import_policy,
    ));
    #[cfg(feature = "html-import")]
    extra_tools.push(meldframe_http::html_import::tool(
        state.clone(),
        shared.clone(),
        html_import_policy,
    ));
    #[cfg(feature = "variant")]
    extra_tools.push(meldframe_http::variant::tool(state.clone(), shared.clone()));
    #[cfg(feature = "mcp")]
    let app = {
        // MCP answers to loopback host names unless MELDFRAME_MCP_HOSTS lists others (comma separated).
        let hosts = std::env::var("MELDFRAME_MCP_HOSTS").unwrap_or_default();
        let mcp = meldframe_http::mcp::McpConfig {
            allowed_hosts: hosts
                .split(',')
                .map(str::trim)
                .filter(|h| !h.is_empty())
                .map(str::to_owned)
                .collect(),
            extra: extra_tools,
            challenge: protected.as_ref().map(|p| p.challenger()),
            // With the resource configured `/mcp` is for agents' tokens: a person's credential is refused there
            // (ADR-0022, slice 15c). Without it the development setup, where an agent shares the editor's token, stays.
            agents_only: protected.is_some(),
        };
        // The metadata of the resource is served beside it, and a 401 of `/mcp` names it (ADR-0022, slice 15b).
        let app = match &protected {
            Some(p) => {
                println!("mcp resource {}", p.resource().as_str());
                println!("mcp metadata {}", p.metadata_url());
                app.merge(p.routes(state.clone()))
            }
            None => app,
        };
        app.merge(meldframe_http::mcp::routes(state, shared.clone(), mcp))
    };
    // Reverse proxies whose X-Forwarded-For is believed (comma-separated addresses); none by default.
    let trusted = trusted_proxies(&std::env::var("MELDFRAME_TRUSTED_PROXIES").unwrap_or_default())?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let served = rt.block_on(async {
        // Installed before the listener, so a signal during start is held and not lost.
        let mut signals = Signals::install()?;
        let listener = tokio::net::TcpListener::bind(addr).await?;
        println!("listening on {addr}");
        println!("{}", settings.summary());
        // Heartbeats and the reaping of silent live clients (ADR-0009) run on this timer.
        tokio::spawn(timer.run());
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

/// The store of the assets in its directory (checked now, so a bad one is an error at start and not a 503 on the
/// first upload) and the count of their bytes.
#[cfg(feature = "assets")]
fn open_assets(
    release: bool,
) -> Result<(Arc<dyn assets::BlobStore>, assets::Usage), Box<dyn std::error::Error>> {
    let dir = meldframe_http::assets::assets_dir(
        release,
        std::env::var("MELDFRAME_ASSETS_DIR").ok().as_deref(),
    )?;
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::metadata(&dir))
        .and_then(|m| match m.permissions().readonly() {
            true => Err(std::io::Error::other("the directory is read-only")),
            false => Ok(()),
        })
        .map_err(|e| format!("MELDFRAME_ASSETS_DIR {dir}: {e}"))?;
    println!("assets in {dir}");
    let blobs: Arc<dyn assets::BlobStore> = Arc::new(assets::DiskBlobs::new(dir));
    let usage = assets::Usage::new(blobs.clone());
    Ok((blobs, usage))
}

/// The addresses of `MELDFRAME_TRUSTED_PROXIES`: comma-separated, blanks ignored; one that is not an address is an
/// error, so a typo does not silently trust nothing.
fn trusted_proxies(spec: &str) -> Result<Vec<std::net::IpAddr>, Box<dyn std::error::Error>> {
    spec.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse().map_err(|_| {
                format!("MELDFRAME_TRUSTED_PROXIES: {s:?} is not an IP address").into()
            })
        })
        .collect()
}

#[cfg(all(test, feature = "capture"))]
mod tests {
    use super::{CAPTURE, CAPTURE_MAX_BYTES, EXPORT_MAX_PIXELS};

    /// The relay and the app layer share one pair of limits: a capture is refused at the same area and the same size as an
    /// export, because both read the same constants (`CAPTURE` holds no number of its own for them). The test fails if a
    /// literal comes back and the two drift.
    #[test]
    fn capture_limits_are_the_app_layers() {
        assert_eq!(CAPTURE.max_pixels, EXPORT_MAX_PIXELS);
        assert_eq!(CAPTURE.max_bytes as u64, CAPTURE_MAX_BYTES);
    }
}
