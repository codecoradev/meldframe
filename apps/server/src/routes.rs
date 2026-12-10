//! The router of the server: every transport over the one state, and the routes and tools of each cargo feature that is
//! on. Nothing here decides who may sign in (`access.rs`) or where the server listens (`boot.rs`).

#[cfg(feature = "capture")]
use crate::capture_cfg;
use meldframe_http::live::{LiveConfig, Timer};
use meldframe_http::{Clock, Shared};
use meldframe_server::SharedServer;
use std::sync::Arc;

/// What the registry says for each tool, read once and handed to its route as a check that asks the caller's principal
/// on every call (ADR-0022, slice 15a): a person's `Ask` is `Auto`, a tier outside an agent's cap is `Deny`, and a tool
/// the registry does not have is `Deny`.
#[derive(Default)]
pub(crate) struct Policies {
    #[cfg(feature = "capture")]
    capture: Option<meldframe_http::Check>,
    #[cfg(feature = "assets")]
    upload: Option<meldframe_http::Check>,
    #[cfg(feature = "design-review")]
    review: Option<meldframe_http::Check>,
    #[cfg(feature = "activity")]
    batches: Option<meldframe_http::activity::Policies>,
    #[cfg(feature = "checkpoints")]
    create: Option<meldframe_http::Check>,
    #[cfg(feature = "checkpoints")]
    state: Option<meldframe_http::Check>,
    #[cfg(feature = "export")]
    export: Option<meldframe_http::Check>,
    #[cfg(feature = "variables-import")]
    import: Option<meldframe_http::Check>,
    #[cfg(feature = "html-import")]
    html_import: Option<meldframe_http::Check>,
    #[cfg(feature = "files")]
    files: Option<meldframe_http::files::Policies>,
}

impl Policies {
    #[allow(unused_variables, reason = "a build with no tool reads nothing")]
    pub(crate) fn of(registry: &meldframe_module::Registry) -> Self {
        Policies {
            #[cfg(feature = "capture")]
            capture: Some(meldframe_http_agents::tool_check(registry, "capture")),
            #[cfg(feature = "assets")]
            upload: Some(meldframe_http_agents::tool_check(
                registry,
                assets::UPLOAD_TOOL,
            )),
            #[cfg(feature = "design-review")]
            review: Some(meldframe_http_agents::tool_check(
                registry,
                design_review::TOOL,
            )),
            #[cfg(feature = "activity")]
            batches: Some(meldframe_http::activity::policies(registry)),
            #[cfg(feature = "checkpoints")]
            create: Some(meldframe_http_agents::tool_check(
                registry,
                meldframe_http::checkpoints::CREATE_TOOL,
            )),
            #[cfg(feature = "checkpoints")]
            state: Some(meldframe_http_agents::tool_check(
                registry,
                meldframe_http::checkpoints::STATE_TOOL,
            )),
            #[cfg(feature = "export")]
            export: Some(meldframe_http_agents::tool_check(registry, export::TOOL)),
            #[cfg(feature = "variables-import")]
            import: Some(meldframe_http_agents::tool_check(
                registry,
                variables_import::TOOL,
            )),
            #[cfg(feature = "html-import")]
            html_import: Some(meldframe_http_agents::tool_check(
                registry,
                html_import::TOOL,
            )),
            #[cfg(feature = "files")]
            files: Some(meldframe_http::files::policies(registry)),
        }
    }
}

/// The stores that live where the files do: in Postgres with them, or in memory.
pub(crate) struct Stores {
    #[cfg(feature = "design-review")]
    reviews: Arc<dyn design_review::ReviewStore>,
    #[cfg(feature = "activity")]
    batches: Arc<dyn activity_store::activity::BatchStore>,
    #[cfg(feature = "checkpoints")]
    checkpoints: Arc<dyn activity_store::checkpoints::CheckpointStore>,
}

impl Stores {
    #[allow(
        unused_variables,
        reason = "a build with none of the stores reads nothing"
    )]
    pub(crate) fn of(backing: &meldframe_server::Backing) -> Self {
        Stores {
            #[cfg(feature = "design-review")]
            reviews: backing.reviews(),
            #[cfg(feature = "activity")]
            batches: backing.batches(),
            #[cfg(feature = "checkpoints")]
            checkpoints: backing.checkpoints(),
        }
    }
}

/// Everything `build` puts together.
pub(crate) struct Parts {
    pub(crate) state: Arc<Shared>,
    pub(crate) shared: Arc<SharedServer>,
    pub(crate) clock: Clock,
    pub(crate) stores: Stores,
    pub(crate) policies: Policies,
    /// The routes of sign-in, grants and approvals, when the server has an OIDC configuration.
    pub(crate) extra: axum::Router,
    #[cfg(feature = "assets")]
    pub(crate) disk: crate::assets_dir::Disk,
    #[cfg(feature = "mcp")]
    pub(crate) protected: Option<meldframe_http_agents::Protected>,
}

/// The router and the timer of the live clients (heartbeats and the reaping of silent ones: spawn it on the runtime
/// that serves).
#[allow(
    unused_variables,
    unused_mut,
    reason = "each cargo feature reads and adds a part"
)]
pub(crate) fn build(parts: Parts) -> (axum::Router, Timer) {
    let Parts {
        state,
        shared,
        clock,
        stores,
        mut policies,
        extra,
        #[cfg(feature = "assets")]
        disk,
        #[cfg(feature = "mcp")]
        protected,
    } = parts;
    #[cfg(feature = "capture")]
    let cap = meldframe_http::capture::Capture::new(
        state.clone(),
        shared.clone(),
        shared.clone(),
        clock.clone(),
        capture_cfg::CAPTURE,
        meldframe_http::capture::Options {
            policy: policies.capture.take().expect("made by Policies::of"),
            ..Default::default()
        },
    );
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
    let mut app = meldframe_http::routes(state.clone())
        .merge(live)
        .merge(health)
        .merge(extra)
        .merge(meldframe_http::snapshot::routes(
            state.clone(),
            shared.clone(),
        ))
        .merge(meldframe_http::changes::routes(
            state.clone(),
            shared.clone(),
        ));
    #[cfg(feature = "capture")]
    {
        app = app.merge(cap.routes());
    }
    // The tools of other crates, served by MCP besides its own.
    #[cfg(feature = "mcp")]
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
                policy: policies.create.take().expect("made by Policies::of"),
                state_policy: policies.state.take().expect("made by Policies::of"),
                publish: publish.clone(),
                past: shared.clone(),
            };
            let reader = shared.clone();
            app = app.merge(meldframe_http::checkpoints::install(
                &state,
                stores.checkpoints,
                reader,
                gate,
            ));
        }
        app = app.merge(meldframe_http::activity::install(
            &state,
            stores.batches,
            shared.clone(),
            publish,
            (
                &mut extra_tools,
                policies.batches.take().expect("made by Policies::of"),
            ),
        ));
    }
    #[cfg(feature = "capture")]
    extra_tools.push(cap.tool());
    #[cfg(feature = "assets")]
    {
        let ops = shared.clone();
        let assets = meldframe_http::assets::Assets::new(
            state.clone(),
            disk.blobs,
            disk.usage,
            Arc::new(move |ws| ops.ops_storage(ws)),
            meldframe_http::assets::Options {
                policy: policies.upload.take().expect("made by Policies::of"),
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
        stores.reviews,
        // A list is a Read of the one tool, which is registered as a Change.
        meldframe_http::check_of(
            meldframe_module::RiskTier::Read,
            Some(meldframe_module::default_policy(
                meldframe_module::RiskTier::Read,
            )),
        ),
        policies.review.take().expect("made by Policies::of"),
    ));
    #[cfg(feature = "export")]
    extra_tools.push(meldframe_http::export::tool(
        state.clone(),
        shared.clone(),
        policies.export.take().expect("made by Policies::of"),
    ));
    #[cfg(feature = "variables-import")]
    extra_tools.push(meldframe_http::variables_import::tool(
        state.clone(),
        policies.import.take().expect("made by Policies::of"),
    ));
    #[cfg(feature = "html-import")]
    extra_tools.push(meldframe_http::html_import::tool(
        state.clone(),
        shared.clone(),
        policies.html_import.take().expect("made by Policies::of"),
    ));
    #[cfg(feature = "variant")]
    extra_tools.push(meldframe_http::variant::tool(state.clone(), shared.clone()));
    // The file list (ADR-0029): `GET` and `POST /v1/files`, `PATCH` and `DELETE /v1/files/{file}`, and its four tools.
    #[cfg(feature = "files")]
    {
        app = app.merge(meldframe_http::files::install(
            &state,
            shared.clone(),
            &mut extra_tools,
            policies.files.take().expect("made by Policies::of"),
        ));
    }
    #[cfg(feature = "mcp")]
    let app = mcp(app, state, shared, extra_tools, protected);
    (app, timer)
}

/// `/mcp`, its metadata and its challenge. MCP answers to loopback host names unless MELDFRAME_MCP_HOSTS lists others
/// (comma separated). With the resource configured `/mcp` is for agents' tokens: a person's credential is refused there
/// (ADR-0022, slice 15c); without it the development setup, where an agent shares the editor's token, stays.
#[cfg(feature = "mcp")]
fn mcp(
    app: axum::Router,
    state: Arc<Shared>,
    shared: Arc<SharedServer>,
    extra: Vec<Arc<dyn meldframe_http::mcp::Extra>>,
    protected: Option<meldframe_http_agents::Protected>,
) -> axum::Router {
    let hosts = std::env::var("MELDFRAME_MCP_HOSTS").unwrap_or_default();
    let config = meldframe_http::mcp::McpConfig {
        allowed_hosts: hosts
            .split(',')
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(str::to_owned)
            .collect(),
        extra,
        challenge: protected.as_ref().map(|p| p.challenger()),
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
    app.merge(meldframe_http::mcp::routes(state, shared, config))
}
