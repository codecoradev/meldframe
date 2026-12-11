mod access;
#[cfg(feature = "assets")]
mod assets_dir;
mod boot;
mod capture_cfg;
mod dev;
mod routes;
mod web;

use meldframe_identity_wire::{Config as SignIn, trusted_proxies_from_env};
use meldframe_server::{Backing, Server, Settings, TOUCH_WINDOW_MS};

fn main() {
    // `admin ...` is a command, not a server (ADR-0022, slice 12): it runs and exits before anything else is read.
    if let Some(code) = meldframe_http_oidc::admin::from_args(&std::env::args().collect::<Vec<_>>())
    {
        std::process::exit(code);
    }
    // Serve only when asked, and read secrets from the environment, never from argv. Postgres (and its
    // migrations) is touched only when serving (DATABASE_URL set, else memory), and only after every refusal that the
    // environment, the address and the profile can make: a host that is misconfigured stops with nothing changed.
    let listen = std::env::var("MELDFRAME_LISTEN").ok();
    // The limits an operator may set (docs/operations.md): a bad value stops the start, serving or not.
    let settings = Settings::from_env().unwrap_or_else(|e| fail(&e));
    // Who may come in (ADR-0022, slices 13a, 14 and 15b): the sign-in configuration and the development tokens are
    // read before anything is opened, and `boot::plan` decides them below, still before the database.
    let sign_in = SignIn::from_env().unwrap_or_else(|e| fail(&e));
    let dev = dev::read().unwrap_or_else(|e| fail(&e));
    let trusted = trusted_proxies_from_env().unwrap_or_else(|e| fail(&e));
    // What the server was asked to be, settled with nothing opened (no database, no socket). `settings` moves into the
    // plan, so what the server needs of it is read first.
    let live = (settings.live_config(), settings.live_max_streams);
    let db_pool = settings.db_pool;
    let log = (settings.log, settings.log_format);
    let plan = listen.as_deref().map(|listen| {
        let env = boot::Env {
            settings,
            sign_in,
            dev,
            trusted,
            web: std::env::var_os(web::VAR),
        };
        boot::plan(listen, env).unwrap_or_else(|e| fail(&e))
    });
    // The log is installed for a server that serves, before it opens anything, so the first request is logged.
    if plan.is_some() {
        meldframe_http_observe::install(log.0, log.1).unwrap_or_else(|e| fail(&e));
    }
    let backing = if plan.is_some() {
        Backing::from_env_sized(db_pool).unwrap_or_else(|e| fail(&e))
    } else {
        Backing::memory()
    };
    // Kept to end the Postgres pool when the server has stopped; a clone shares the pool.
    let closer = backing.clone();
    // `with_live` resets the touch hints, so it comes first.
    let server = Server::assemble_in(Vec::new(), backing)
        .with_live(live.0, live.1)
        .with_touch_hints(TOUCH_WINDOW_MS);
    for module in server.registry().module_names() {
        println!("module {module}");
    }
    for tool in server.registry().agent_tools() {
        println!("tool {} ({})", tool.name, tool.tier.as_str());
    }
    if let Some(plan) = plan {
        match boot::serve(plan, server, &closer) {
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
