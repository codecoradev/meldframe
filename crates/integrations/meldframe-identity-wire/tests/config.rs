//! The configuration of the operator, read from a map: all or nothing, the secret from a variable or a file, and every
//! error names a variable and repeats no value.

use meldframe_identity::SignupPolicy;
use meldframe_identity_wire::{
    CLIENT_ID, CLIENT_SECRET, CLIENT_SECRET_FILE, Config, OPEN_SIGNUP_CAP, SIGNUP,
};
use std::collections::BTreeMap;

const SECRET: &str = "test-secret-0123456789abcdef";

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn base() -> Vec<(&'static str, &'static str)> {
    vec![
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", "http://127.0.0.1:9"),
        (CLIENT_ID, "meldframe-web"),
        (CLIENT_SECRET, SECRET),
    ]
}

fn read(vars: &[(&str, &str)]) -> Result<Option<Config>, String> {
    let vars = map(vars);
    Config::from_lookup(|n| vars.get(n).cloned(), |_| Err(()))
}

fn read_with_file(vars: &[(&str, &str)], file: Result<&str, ()>) -> Result<Option<Config>, String> {
    let vars = map(vars);
    Config::from_lookup(|n| vars.get(n).cloned(), |_| file.map(str::to_owned))
}

fn without(drop: &str) -> Vec<(&'static str, &'static str)> {
    base().into_iter().filter(|(k, _)| *k != drop).collect()
}

fn refused(vars: &[(&str, &str)], named: &str) {
    let err = read(vars).expect_err("a bad configuration");
    assert!(err.contains(named), "{named}: {err}");
    assert!(!err.contains(SECRET), "{err}");
}

#[test]
fn nothing_set_is_no_sign_in() {
    assert!(read(&[]).unwrap().is_none());
}

#[test]
fn the_whole_set_is_a_configuration_with_the_callback_the_provider_must_have_registered() {
    let config = read(&base()).unwrap().expect("a configuration");
    // And it can be wired: the host asks before it opens a database.
    meldframe_identity_wire::check(&config).expect("the configuration can be wired");
    assert_eq!(config.origin.as_str(), "https://meldframe.example");
    assert_eq!(
        config.oidc.redirect_uri(),
        "https://meldframe.example/v1/auth/callback"
    );
    assert_eq!(config.signup, SignupPolicy::Allowlist, "closed by default");
    let debug = format!("{config:?}");
    assert!(!debug.contains(SECRET), "{debug}");
}

#[test]
fn a_part_that_is_missing_stops_the_start_and_names_the_variable() {
    refused(&without(CLIENT_ID), CLIENT_ID);
    refused(&without(CLIENT_SECRET), CLIENT_SECRET);
    refused(&without("MELDFRAME_OIDC_ISSUER"), "MELDFRAME_OIDC_ISSUER");
    refused(
        &without("MELDFRAME_PUBLIC_ORIGIN"),
        "MELDFRAME_PUBLIC_ORIGIN",
    );
}

#[test]
fn a_sign_in_variable_without_the_origin_and_the_issuer_is_a_half_configuration() {
    for name in [CLIENT_ID, CLIENT_SECRET, CLIENT_SECRET_FILE, SIGNUP] {
        refused(&[(name, "x")], name);
    }
}

#[test]
fn an_https_issuer_is_for_a_name_and_an_address_in_its_place_is_refused() {
    // The real shapes: Gatehouse at an https issuer with a path (`MELDFRAME_OIDC_ISSUER`, ADR-0022 slice 10).
    for issuer in [
        "https://identity.azfirazka.com/api/auth",
        "https://gatehouse-labs.azfirazka.com/api/auth",
    ] {
        let mut vars = without("MELDFRAME_OIDC_ISSUER");
        vars.push(("MELDFRAME_OIDC_ISSUER", issuer));
        let config = read(&vars).unwrap().expect("a configuration");
        assert_eq!(config.oidc.issuer(), issuer);
        meldframe_identity_wire::check(&config).expect("the configuration can be wired");
    }
    for issuer in [
        "https://203.0.113.7",
        "https://[2001:db8::1]/api/auth",
        "https://localhost",
        "http://gatehouse.example",
    ] {
        let mut vars = without("MELDFRAME_OIDC_ISSUER");
        vars.push(("MELDFRAME_OIDC_ISSUER", issuer));
        refused(&vars, "MELDFRAME_OIDC_ISSUER");
    }
}

#[test]
fn the_secret_is_a_variable_or_a_file_and_never_both() {
    let mut both = base();
    both.push((CLIENT_SECRET_FILE, "/run/secrets/web"));
    refused(&both, CLIENT_SECRET_FILE);

    let mut file = without(CLIENT_SECRET);
    file.push((CLIENT_SECRET_FILE, "/run/secrets/web"));
    // One trailing line break is the editor's, not the secret's.
    for text in [SECRET.to_owned() + "\n", SECRET.to_owned() + "\r\n"] {
        assert!(read_with_file(&file, Ok(&text)).unwrap().is_some());
    }
    // Only one: a second line break stays in the secret, which the client refuses as a control character.
    let two = SECRET.to_owned() + "\n\n";
    assert!(read_with_file(&file, Ok(&two)).is_err());
    let err = read_with_file(&file, Err(())).unwrap_err();
    assert!(err.contains(CLIENT_SECRET_FILE), "{err}");
    assert!(!err.contains("/run/secrets"), "{err}");

    let mut empty = without(CLIENT_SECRET);
    empty.push((CLIENT_SECRET_FILE, ""));
    refused(&empty, CLIENT_SECRET_FILE);
}

#[test]
fn a_file_that_holds_nothing_or_too_much_is_no_secret() {
    let mut file = without(CLIENT_SECRET);
    file.push((CLIENT_SECRET_FILE, "/run/secrets/web"));
    assert!(read_with_file(&file, Ok("")).is_err());
    assert!(read_with_file(&file, Ok(&"x".repeat(5000))).is_err());
}

#[test]
fn sign_up_is_closed_by_default_and_open_is_capped() {
    let mut vars = base();
    vars.push((SIGNUP, "allow-list"));
    assert_eq!(
        read(&vars).unwrap().unwrap().signup,
        SignupPolicy::Allowlist
    );
    let mut vars = base();
    vars.push((SIGNUP, "open"));
    assert_eq!(
        read(&vars).unwrap().unwrap().signup,
        SignupPolicy::Open {
            max_people: OPEN_SIGNUP_CAP
        }
    );
    let mut vars = base();
    vars.push((SIGNUP, "everyone"));
    let err = read(&vars).unwrap_err();
    assert!(err.contains(SIGNUP), "{err}");
    assert!(!err.contains("everyone"), "{err}");
}

#[test]
fn an_unacceptable_secret_names_the_variable_it_came_from() {
    // From the file: the file's variable, and not the one that was never set.
    let mut vars = without(CLIENT_SECRET);
    vars.push((CLIENT_SECRET_FILE, "/run/secrets/web"));
    let err = read_with_file(&vars, Ok("a secret with a \u{7} control")).unwrap_err();
    assert!(err.contains(CLIENT_SECRET_FILE), "{err}");
    assert!(!err.contains(&format!("{CLIENT_SECRET}:")), "{err}");
    // From the variable: the variable.
    let mut vars = without(CLIENT_SECRET);
    vars.push((CLIENT_SECRET, "a secret with a \u{7} control"));
    let err = read(&vars).unwrap_err();
    assert!(err.contains(CLIENT_SECRET), "{err}");
    assert!(!err.contains(CLIENT_SECRET_FILE), "{err}");
}

#[test]
fn the_id_token_lifetime_is_set_by_the_variable_and_a_bad_one_names_it() {
    // Unset: the crate's recommended one hour.
    let config = read(&base()).unwrap().expect("a configuration");
    assert_eq!(config.oidc.id_token_lifetime(), 3_600);

    // The provider's default (better-auth issues 10-hour ID tokens) is named by the operator.
    let vars = map(&[
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", "http://127.0.0.1:9"),
        (CLIENT_ID, "meldframe-web"),
        (CLIENT_SECRET, SECRET),
        ("MELDFRAME_OIDC_ID_TOKEN_TTL_S", "36000"),
    ]);
    let config = Config::from_lookup(|n| vars.get(n).cloned(), |_| Err(()))
        .unwrap()
        .expect("a configuration");
    assert_eq!(config.oidc.id_token_lifetime(), 36_000);

    // Zero and a non-number are refused, each naming the variable.
    let mut vars = map(&base());
    vars.insert("MELDFRAME_OIDC_ID_TOKEN_TTL_S".into(), "0".into());
    refused(
        &vars
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<Vec<_>>(),
        "MELDFRAME_OIDC_ID_TOKEN_TTL_S",
    );
    let mut vars = map(&base());
    vars.insert("MELDFRAME_OIDC_ID_TOKEN_TTL_S".into(), "hour".into());
    refused(
        &vars
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<Vec<_>>(),
        "MELDFRAME_OIDC_ID_TOKEN_TTL_S",
    );
}

#[test]
fn the_settings_builder_refuses_a_zero_id_token_lifetime() {
    let s = meldframe_http_oidc::Settings::new(
        "http://127.0.0.1:9",
        "meldframe-web",
        SECRET,
        "http://127.0.0.1:8085/v1/auth/callback",
    )
    .unwrap();
    let s = s.id_token_lifetime_secs(36_000).unwrap();
    assert!(s.clone().id_token_lifetime_secs(0).is_err());
    assert_eq!(s.id_token_lifetime(), 36_000);
}
