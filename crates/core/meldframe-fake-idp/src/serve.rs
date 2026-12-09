//! The fake identity provider as a process (ADR-0022, M2 closing proof): `meldframe-fake-idp-serve --origin <origin>`
//! starts `meldframe_fake_idp::FakeIdp` on a loopback port the system picks, registers the one confidential web client of
//! the server that is reached at `<origin>` (its redirect address `<origin>/v1/auth/callback` and its back-channel logout
//! address `<origin>/v1/auth/backchannel-logout`), prints one line, `READY <issuer>`, and serves until it is stopped.
//! `/authorize` signs the scripted person in with no screen, so a browser that follows the redirects is signed in; a GET of
//! `<issuer>/end-session?client_id=<id>` ends that sign-in and posts the back-channel logout token to the server.
//!
//! The client id is `MELDFRAME_FAKE_IDP_CLIENT_ID` (default `meldframe-web`) and its secret is
//! `MELDFRAME_FAKE_IDP_CLIENT_SECRET`, read from the environment only (never an argument, never printed). The server is
//! given the same two values as `MELDFRAME_OIDC_CLIENT_ID` and `MELDFRAME_OIDC_CLIENT_SECRET`. The fake signs with fixed
//! test keys that secure nothing: this is a development and test tool, never a provider.
//!
//! Optionally it registers one public client for an agent, which is how a script plays an MCP client and brings a grant
//! that waits for a person: `MELDFRAME_FAKE_IDP_AGENT_CLIENT_ID` and `MELDFRAME_FAKE_IDP_AGENT_REDIRECT` (an `http` loopback
//! address with a port and a path and no fragment), both or neither. The agent then runs the code flow with PKCE at `/authorize` and
//! `/token` with `resource=<origin>/mcp` and gets an access token for it. Unset, only the web client is registered.

use meldframe_fake_idp::{Client, FakeIdp, Person, Settings};
use std::io::Write;
use std::process::ExitCode;

const USAGE: &str = "usage: meldframe-fake-idp-serve --origin <http://127.0.0.1:PORT> [--sub <subject>] [--name <name>]\n\
the client secret is read from MELDFRAME_FAKE_IDP_CLIENT_SECRET (16 to 1,024 printable ASCII characters, no space), \
the client id from MELDFRAME_FAKE_IDP_CLIENT_ID (default meldframe-web)";

fn main() -> ExitCode {
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime.block_on(run()),
        Err(e) => refuse(&format!("no runtime: {e}")),
    }
}

fn refuse(text: &str) -> ExitCode {
    eprintln!("meldframe-fake-idp-serve: {text}");
    ExitCode::from(2)
}

/// The value after `name`: `Ok(None)` when the flag is absent, `Err` when it is given twice.
fn flag(args: &[String], name: &str) -> Result<Option<String>, String> {
    let mut found = None;
    for pair in args.chunks(2) {
        if pair[0] == name && found.replace(pair[1].clone()).is_some() {
            return Err(format!("{name} is given twice"));
        }
    }
    Ok(found)
}

/// Printable ASCII with no space, within `lo..=hi` bytes: what an id or a secret must be to travel in a form.
fn plain(text: &str, lo: usize, hi: usize) -> bool {
    (lo..=hi).contains(&text.len()) && text.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// `http://127.0.0.1:<port>` or `http://localhost:<port>` with no path: the only origins the fake delivers to.
fn loopback_origin(origin: &str) -> bool {
    let Some((host, port)) = origin
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once(':'))
    else {
        return false;
    };
    matches!(host, "127.0.0.1" | "localhost") && meldframe_text::port_number(port, None)
}

/// `http://127.0.0.1:<port>/<path>` or the same on `localhost`: the one kind of redirect address an agent client may have.
fn loopback_redirect(uri: &str) -> bool {
    uri.strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(authority, path)| {
            loopback_origin(&format!("http://{authority}"))
                && !path.is_empty()
                && !uri.contains('#')
                && uri.bytes().all(|b| (0x21..=0x7e).contains(&b))
        })
}

/// The optional agent client: both variables or neither.
fn agent_client() -> Result<Option<Client>, String> {
    let id = std::env::var("MELDFRAME_FAKE_IDP_AGENT_CLIENT_ID").ok();
    let redirect = std::env::var("MELDFRAME_FAKE_IDP_AGENT_REDIRECT").ok();
    match (id, redirect) {
        (None, None) => Ok(None),
        (Some(id), Some(redirect)) => {
            if !plain(&id, 1, 256) {
                return Err("MELDFRAME_FAKE_IDP_AGENT_CLIENT_ID is not a plain client id".to_owned());
            }
            if !loopback_redirect(&redirect) {
                return Err("MELDFRAME_FAKE_IDP_AGENT_REDIRECT must be http://127.0.0.1:<port>/<path> or on localhost".to_owned());
            }
            Ok(Some(Client::public(&id).redirect(&redirect)))
        }
        _ => Err("MELDFRAME_FAKE_IDP_AGENT_CLIENT_ID and MELDFRAME_FAKE_IDP_AGENT_REDIRECT are given together or not at all".to_owned()),
    }
}

fn settings(args: &[String]) -> Result<Settings, String> {
    let known = ["--origin", "--sub", "--name"];
    if !args.len().is_multiple_of(2) || args.chunks(2).any(|p| !known.contains(&p[0].as_str())) {
        return Err(format!("the arguments are not understood\n{USAGE}"));
    }
    let origin = flag(args, "--origin")?.ok_or(format!("--origin is required\n{USAGE}"))?;
    if !loopback_origin(&origin) {
        return Err(
            "--origin must be http://127.0.0.1:<port> or http://localhost:<port>".to_owned(),
        );
    }
    let id = std::env::var("MELDFRAME_FAKE_IDP_CLIENT_ID")
        .unwrap_or_else(|_| "meldframe-web".to_owned());
    if !plain(&id, 1, 256) {
        return Err("MELDFRAME_FAKE_IDP_CLIENT_ID is not a plain client id".to_owned());
    }
    let secret = std::env::var("MELDFRAME_FAKE_IDP_CLIENT_SECRET")
        .map_err(|_| "MELDFRAME_FAKE_IDP_CLIENT_SECRET is not set".to_owned())?;
    if !plain(&secret, 16, 1024) {
        return Err("MELDFRAME_FAKE_IDP_CLIENT_SECRET must be 16 to 1,024 printable ASCII characters with no space".to_owned());
    }
    let sub = flag(args, "--sub")?.unwrap_or_else(|| "gh_person_1".to_owned());
    let name = flag(args, "--name")?.unwrap_or_else(|| "Test Person".to_owned());
    if !plain(&sub, 1, 128) || meldframe_text::plain(&name, 128, 512).is_err() {
        return Err("--sub or --name is not a plain value".to_owned());
    }
    let client = Client::confidential(&id, &secret)
        .redirect(&format!("{origin}/v1/auth/callback"))
        .backchannel_logout(&format!("{origin}/v1/auth/backchannel-logout"));
    let mut clients = vec![client];
    clients.extend(agent_client()?);
    let mut settings = Settings::new(clients);
    settings.person = Some(Person { sub, name });
    Ok(settings)
}

async fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let settings = match settings(&args) {
        Ok(settings) => settings,
        Err(text) => return refuse(&text),
    };
    let idp = match FakeIdp::start(settings).await {
        Ok(idp) => idp,
        Err(e) => return refuse(&format!("the fake did not start: {e}")),
    };
    // `println!` panics on a closed pipe: a caller that stopped reading must not stop the provider.
    let _ = writeln!(std::io::stdout(), "READY {}", idp.issuer());
    let _ = std::io::stdout().flush();
    let _ = tokio::signal::ctrl_c().await;
    drop(idp);
    ExitCode::SUCCESS
}
