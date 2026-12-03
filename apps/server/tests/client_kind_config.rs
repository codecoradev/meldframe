//! How an operator sets the client kinds (E8.1.8): the list of accepted kinds (`MELDFRAME_CLIENT_KINDS`) and the kind of a
//! development token (`MELDFRAME_DEV_TOKEN_KINDS`). A bad value is an error that names the variable and never repeats a
//! token; an unset one changes nothing.

use futures_util::FutureExt;
use meldframe_host::{AcceptedKinds, ClientKind, Principal};
use meldframe_http::{Authenticator, Credential, DevTokens, Identity};
use meldframe_server::settings::{CLIENT_KINDS, Settings};
use std::collections::HashMap;

const A: &str = "agent-token-aaaaaaaa-1";
const D: &str = "desktop-token-cccccc-3";

/// The principal behind `token`: a table of development tokens answers at once, so the future is ready.
fn principal_of(t: &DevTokens, token: &str) -> Option<Principal> {
    let answer = t.authenticate(Credential::bearer(token)).now_or_never();
    answer.expect("ready").ok().map(Identity::into_principal)
}

fn settings(value: Option<&str>) -> Result<Settings, String> {
    let map: HashMap<&str, String> = value
        .map(|v| (CLIENT_KINDS, v.to_owned()))
        .into_iter()
        .collect();
    Settings::from_lookup(|name| map.get(name).cloned())
}

fn kinds_of(s: &Settings) -> Vec<ClientKind> {
    ClientKind::ALL
        .into_iter()
        .filter(|k| s.client_kinds.accepts(*k))
        .collect()
}

#[test]
fn unset_accepts_every_kind_and_a_list_accepts_exactly_its_kinds() {
    assert_eq!(settings(None).unwrap(), Settings::default());
    assert_eq!(kinds_of(&settings(None).unwrap()), ClientKind::ALL);
    let s = settings(Some(" web , desktop ")).unwrap();
    assert_eq!(kinds_of(&s), [ClientKind::Web, ClientKind::Desktop]);
    assert_eq!(
        kinds_of(&settings(Some("agent")).unwrap()),
        [ClientKind::Agent]
    );
    assert_eq!(
        kinds_of(&settings(Some("web,web")).unwrap()),
        [ClientKind::Web]
    );
}

#[test]
fn a_bad_list_is_an_error_that_names_the_variable() {
    for bad in [
        "",
        " ",
        "phone",
        "web,,agent",
        "Web",
        "web;agent",
        "web,mobile",
    ] {
        let err = settings(Some(bad)).unwrap_err();
        assert!(err.contains(CLIENT_KINDS), "{bad:?}: {err}");
    }
}

#[test]
fn the_summary_line_lists_the_accepted_kinds() {
    let line = settings(Some("desktop,web")).unwrap().summary();
    assert!(line.contains("client_kinds=web,desktop"), "{line}");
    assert!(
        Settings::default()
            .summary()
            .contains("client_kinds=web,desktop,agent")
    );
}

#[test]
fn a_dev_token_is_an_agent_unless_the_configuration_gives_it_a_kind() {
    let spec = format!("{A}:ws_1:agent:a,{D}:ws_1:user:d");
    let plain = DevTokens::parse(&spec).unwrap();
    assert_eq!(
        principal_of(&plain, D).unwrap().client_kind(),
        ClientKind::Agent
    );
    let set = DevTokens::parse(&spec)
        .unwrap()
        .with_kinds(&format!("{D}=desktop"))
        .unwrap();
    assert_eq!(
        principal_of(&set, D).unwrap().client_kind(),
        ClientKind::Desktop
    );
    assert_eq!(
        principal_of(&set, A).unwrap().client_kind(),
        ClientKind::Agent
    );
    // The kind is not part of who the principal is: the workspace and the actor are as they were.
    let who = principal_of(&set, D).unwrap();
    assert_eq!(
        (who.workspace.as_str(), who.actor.as_str()),
        ("ws_1", "user:d")
    );
    assert_eq!(Principal::new("ws_1", "x").client_kind(), ClientKind::Agent);
}

#[test]
fn a_bad_kind_entry_is_an_error_that_does_not_echo_the_token() {
    let spec = format!("{A}:ws_1:agent:a");
    for bad in [
        format!("{A}=phone"),
        A.to_owned(),
        "unlisted-token-0000000=web".to_owned(),
        format!("{A}=web,{A}=desktop"),
        format!("{A}=web,"),
        String::new(),
    ] {
        let err = DevTokens::parse(&spec)
            .unwrap()
            .with_kinds(&bad)
            .unwrap_err()
            .to_string();
        assert!(
            !err.contains(A) && !err.contains("unlisted-token"),
            "{bad}: {err}"
        );
    }
}

#[test]
fn the_accepted_set_prints_in_a_fixed_order() {
    assert_eq!(
        AcceptedKinds::parse("agent,web").unwrap().names(),
        "web, agent"
    );
    assert_eq!(AcceptedKinds::default(), AcceptedKinds::all());
}
