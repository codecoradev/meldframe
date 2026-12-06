//! The start refuses before it touches the database (ADR-0022, slice 13a): a host that is misconfigured stops with
//! nothing connected and nothing migrated. `DATABASE_URL` names a port nobody listens on, so a start that got as far as
//! the database would fail on the connection, with other words than the refusal this test looks for; each case below
//! has a control that does reach the connection and says so.

use std::process::{Command, Output, Stdio};

/// A database that is not there: nothing listens on port 1.
const NO_DATABASE: &str = "postgres://nobody:nothing@127.0.0.1:1/none";

fn run(vars: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_meldframe-server"))
        .env_clear()
        .env("DATABASE_URL", NO_DATABASE)
        .envs(vars.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the server binary runs")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

const TOKENS: (&str, &str) = (
    "MELDFRAME_DEV_TOKENS",
    "0123456789abcdef-token:ws_1:agent:t",
);

#[test]
fn the_control_reaches_the_database_and_fails_there() {
    let out = run(&[("MELDFRAME_LISTEN", "127.0.0.1:0"), TOKENS]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    // The words of the connection, not of a refusal of the configuration: the unreachable database is really tried.
    assert!(
        !err.contains("no way to sign in") && !err.contains("MELDFRAME_ALLOW_DEV_PUBLIC"),
        "{err}"
    );
    assert!(
        err.contains("meldframe-server:") && err.to_lowercase().contains("connect"),
        "the control did not fail on the connection: {err}"
    );
}

#[test]
fn no_way_to_sign_in_is_refused_before_the_database() {
    let out = run(&[("MELDFRAME_LISTEN", "127.0.0.1:0")]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("no way to sign in"), "{err}");
}

#[test]
fn development_tokens_on_a_public_address_are_refused_before_the_database() {
    let out = run(&[("MELDFRAME_LISTEN", "0.0.0.0:0"), TOKENS]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("MELDFRAME_ALLOW_DEV_PUBLIC"), "{err}");
}

#[test]
fn an_address_that_does_not_parse_is_refused_before_the_database() {
    let out = run(&[("MELDFRAME_LISTEN", "not an address"), TOKENS]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(
        err.to_lowercase().contains("invalid socket address"),
        "{err}"
    );
}
