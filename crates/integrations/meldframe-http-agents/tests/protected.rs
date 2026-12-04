//! The protected resource of `/mcp` (ADR-0022, slice 15b), held to its golden files: the document and the challenge of
//! every kind are fixed text made from the configuration alone, so what a client is told cannot depend on a request.

use meldframe_auth::PublicOrigin;
use meldframe_http::Unauthenticated;
use meldframe_http_agents::{OIDC_ISSUER, PUBLIC_ORIGIN, Protected, ProtectedError, TIER_SCOPES};
use meldframe_oidc::{ChallengeError, MetadataError, ResourceError, TierMode, TierSet};
use std::collections::HashMap;

const ORIGIN: &str = "https://meldframe.example";
const ISSUER: &str = "https://gatehouse.example";
const URL: &str = "https://meldframe.example/.well-known/oauth-protected-resource/mcp";

fn golden(name: &str) -> String {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn made(mode: TierMode) -> Protected {
    let origin = PublicOrigin::parse(ORIGIN).unwrap();
    Protected::new(&origin, ISSUER, mode).unwrap()
}

fn text(p: &Protected, why: Unauthenticated) -> &str {
    p.challenge(why).to_str().unwrap()
}

#[test]
fn the_document_is_the_golden_file_in_both_modes() {
    assert_eq!(made(TierMode::Off).document(), golden("document-off.json"));
    assert_eq!(
        made(TierMode::Required).document(),
        golden("document-required.json")
    );
}

#[test]
fn the_challenge_of_each_kind_is_the_golden_file_in_both_modes() {
    let off = made(TierMode::Off);
    assert_eq!(
        text(&off, Unauthenticated::Missing),
        golden("challenge-missing-off.txt")
    );
    assert_eq!(
        text(&off, Unauthenticated::Invalid),
        golden("challenge-invalid-off.txt")
    );
    let required = made(TierMode::Required);
    assert_eq!(
        text(&required, Unauthenticated::Missing),
        golden("challenge-missing-required.txt")
    );
    assert_eq!(
        text(&required, Unauthenticated::Invalid),
        golden("challenge-invalid-required.txt")
    );
}

/// The grammar of RFC 6750 section 3 and RFC 9110 section 11.6.1, read back: the scheme, then comma separated
/// `name="value"` pairs with the names in the order the ADR gives, one `resource_metadata`, and no `error` on a
/// request that sent no token.
#[test]
fn the_challenge_reads_back_as_the_header_grammar() {
    for mode in [TierMode::Off, TierMode::Required] {
        let p = made(mode);
        for why in [Unauthenticated::Missing, Unauthenticated::Invalid] {
            let value = text(&p, why);
            let params = value
                .strip_prefix("Bearer ")
                .expect("the Bearer scheme, one space");
            let pairs: Vec<(&str, &str)> = params
                .split(", ")
                .map(|pair| {
                    let (name, quoted) = pair.split_once('=').expect("name=value");
                    let inner = quoted
                        .strip_prefix('"')
                        .and_then(|q| q.strip_suffix('"'))
                        .expect("a quoted string");
                    assert!(!inner.contains(['"', '\\']), "no escape is needed: {inner}");
                    (name, inner)
                })
                .collect();
            let names: Vec<&str> = pairs.iter().map(|(n, _)| *n).collect();
            let expected: &[&str] = match (why, mode) {
                (Unauthenticated::Missing, TierMode::Off) => &["resource_metadata"],
                (Unauthenticated::Missing, TierMode::Required) => &["resource_metadata", "scope"],
                (Unauthenticated::Invalid, TierMode::Off) => {
                    &["error", "error_description", "resource_metadata"]
                }
                (Unauthenticated::Invalid, TierMode::Required) => {
                    &["error", "error_description", "resource_metadata", "scope"]
                }
            };
            assert_eq!(names, expected, "{value}");
            let metadata = pairs
                .iter()
                .find(|(n, _)| *n == "resource_metadata")
                .unwrap()
                .1;
            assert_eq!(metadata, URL);
            assert_eq!(metadata, p.metadata_url());
            assert!(
                value.is_ascii() && !value.contains(['\r', '\n', '\t']),
                "{value:?}"
            );
            let error = pairs.iter().find(|(n, _)| *n == "error").map(|(_, v)| *v);
            assert_eq!(
                error,
                (why == Unauthenticated::Invalid).then_some("invalid_token")
            );
        }
    }
}

#[test]
fn with_the_tiers_off_no_scope_is_ever_written() {
    let off = made(TierMode::Off);
    for why in [Unauthenticated::Missing, Unauthenticated::Invalid] {
        assert!(!text(&off, why).contains("scope="));
        assert!(!text(&off, why).contains("meldframe:"));
    }
    assert!(!off.document().contains("meldframe:"));
    // A tier that nothing can ask for is no challenge at all.
    assert_eq!(
        off.insufficient_scope(TierSet::all()).unwrap_err(),
        ProtectedError::Challenge(ChallengeError::TiersOff)
    );
}

#[test]
fn with_the_tiers_required_a_client_is_sent_to_ask_for_refresh_and_every_tier() {
    let p = made(TierMode::Required);
    for why in [Unauthenticated::Missing, Unauthenticated::Invalid] {
        assert!(
            text(&p, why).ends_with(
                r#"scope="offline_access meldframe:read meldframe:change meldframe:delete""#
            ),
            "{}",
            text(&p, why)
        );
    }
    assert_eq!(p.mode(), TierMode::Required);
    assert_eq!(made(TierMode::Off).mode(), TierMode::Off);
}

#[test]
fn an_insufficient_scope_challenge_names_the_tiers_held_and_the_one_needed_and_read() {
    let p = made(TierMode::Required);
    let delete_and_read = TierSet::new(false, false, true);
    let value = p.insufficient_scope(delete_and_read).unwrap();
    // Read is added: a token without it is refused as invalid, so a client asking for Delete alone would loop.
    assert_eq!(
        value.to_str().unwrap(),
        golden("challenge-insufficient-required.txt")
    );
    let all = p.insufficient_scope(TierSet::all()).unwrap();
    assert!(
        all.to_str().unwrap().ends_with(
            r#"scope="offline_access meldframe:read meldframe:change meldframe:delete""#
        )
    );
    assert_eq!(
        p.insufficient_scope(TierSet::none()).unwrap_err(),
        ProtectedError::Challenge(ChallengeError::NoTierNamed)
    );
}

#[test]
fn the_document_has_the_members_of_rfc_9728_that_the_adr_names() {
    for (mode, scopes) in [
        (TierMode::Off, vec!["offline_access"]),
        (
            TierMode::Required,
            vec![
                "offline_access",
                "meldframe:read",
                "meldframe:change",
                "meldframe:delete",
            ],
        ),
    ] {
        let doc: serde_json::Value = serde_json::from_str(made(mode).document()).unwrap();
        assert_eq!(doc["resource"], "https://meldframe.example/mcp");
        assert_eq!(doc["authorization_servers"], serde_json::json!([ISSUER]));
        assert_eq!(
            doc["bearer_methods_supported"],
            serde_json::json!(["header"])
        );
        assert_eq!(doc["scopes_supported"], serde_json::json!(scopes));
        assert_eq!(doc.as_object().unwrap().len(), 4, "no other member");
    }
}

#[test]
fn the_resource_and_the_address_of_its_document_follow_the_origin() {
    for (origin, resource, url) in [
        (
            "https://meldframe.example",
            "https://meldframe.example/mcp",
            "https://meldframe.example/.well-known/oauth-protected-resource/mcp",
        ),
        (
            "https://meldframe.example:8443",
            "https://meldframe.example:8443/mcp",
            "https://meldframe.example:8443/.well-known/oauth-protected-resource/mcp",
        ),
        (
            "http://127.0.0.1:8080",
            "http://127.0.0.1:8080/mcp",
            "http://127.0.0.1:8080/.well-known/oauth-protected-resource/mcp",
        ),
        (
            "http://localhost:3000",
            "http://localhost:3000/mcp",
            "http://localhost:3000/.well-known/oauth-protected-resource/mcp",
        ),
        (
            "http://[::1]:8080",
            "http://[::1]:8080/mcp",
            "http://[::1]:8080/.well-known/oauth-protected-resource/mcp",
        ),
    ] {
        let p = Protected::new(
            &PublicOrigin::parse(origin).unwrap(),
            "http://localhost:9000/tenant/a",
            TierMode::Off,
        )
        .unwrap();
        assert_eq!(p.resource().as_str(), resource, "{origin}");
        assert_eq!(p.metadata_url(), url, "{origin}");
        assert!(
            text(&p, Unauthenticated::Missing).contains(&format!("resource_metadata=\"{url}\""))
        );
        assert!(
            p.document()
                .contains(&format!("\"resource\":\"{resource}\""))
        );
        assert!(
            p.document()
                .contains("\"authorization_servers\":[\"http://localhost:9000/tenant/a\"]")
        );
    }
}

#[test]
fn an_origin_that_cannot_make_a_resource_is_refused() {
    // An https origin whose host has one label is an origin, and no resource identifier (two labels at least).
    let origin = PublicOrigin::parse("https://intranet").unwrap();
    assert_eq!(
        Protected::new(&origin, ISSUER, TierMode::Off).unwrap_err(),
        ProtectedError::Resource(ResourceError::BadAddress)
    );
}

#[test]
fn an_issuer_that_is_not_a_plain_address_is_refused() {
    let origin = PublicOrigin::parse(ORIGIN).unwrap();
    for issuer in [
        "",
        "gatehouse.example",
        "http://gatehouse.example",
        "ftp://gatehouse.example",
        "https://gatehouse.example?x=1",
        "https://gatehouse.example#frag",
        "https://user:pw@gatehouse.example",
        "https://Gatehouse.Example",
        "https://gatehouse",
        "https://gatehouse.example/\"quoted",
        "https://gatehouse.example/back\\slash",
        "https://gatehouse.example/line\r\nbreak",
        "https://gatehouse.example/sp ace",
        "https://gatehouse.example/%2e%2e/x",
        "https://gatehouse.example/../x",
        "https://127.0.0.1",
    ] {
        assert_eq!(
            Protected::new(&origin, issuer, TierMode::Required).unwrap_err(),
            ProtectedError::Metadata(MetadataError::BadAuthorizationServer),
            "{issuer:?}"
        );
    }
}

fn lookup(pairs: &[(&'static str, &str)]) -> Result<Option<Protected>, String> {
    let map: HashMap<&str, String> = pairs.iter().map(|(k, v)| (*k, (*v).to_owned())).collect();
    Protected::from_lookup(|name| map.get(name).cloned())
}

#[test]
fn with_nothing_set_there_is_no_protected_resource() {
    assert!(lookup(&[]).unwrap().is_none());
}

#[test]
fn a_full_configuration_makes_the_resource_and_the_tier_word_picks_the_mode() {
    let base = [(PUBLIC_ORIGIN, ORIGIN), (OIDC_ISSUER, ISSUER)];
    let off = lookup(&base).unwrap().unwrap();
    assert_eq!(off.document(), golden("document-off.json"));
    let spelled_off = lookup(&[base[0], base[1], (TIER_SCOPES, "off")])
        .unwrap()
        .unwrap();
    assert_eq!(spelled_off.document(), golden("document-off.json"));
    let required = lookup(&[base[0], base[1], (TIER_SCOPES, "required")])
        .unwrap()
        .unwrap();
    assert_eq!(required.document(), golden("document-required.json"));
    assert_eq!(required.mode(), TierMode::Required);
}

#[test]
fn a_half_configuration_stops_the_start_and_names_both_variables() {
    let only_origin = lookup(&[(PUBLIC_ORIGIN, ORIGIN)]).unwrap_err();
    assert!(
        only_origin.contains(PUBLIC_ORIGIN) && only_origin.contains(OIDC_ISSUER),
        "{only_origin}"
    );
    let only_issuer = lookup(&[(OIDC_ISSUER, ISSUER)]).unwrap_err();
    assert!(
        only_issuer.contains(PUBLIC_ORIGIN) && only_issuer.contains(OIDC_ISSUER),
        "{only_issuer}"
    );
    // The tier switch alone is a mistake to show, not a switch that does nothing.
    for tiers in ["off", "required"] {
        let e = lookup(&[(TIER_SCOPES, tiers)]).unwrap_err();
        assert!(e.contains(TIER_SCOPES), "{e}");
    }
}

#[test]
fn a_bad_value_stops_the_start_and_names_its_variable() {
    let good = [(PUBLIC_ORIGIN, ORIGIN), (OIDC_ISSUER, ISSUER)];
    let with = |name: &'static str, value: &'static str| -> Vec<(&'static str, &'static str)> {
        let mut v: Vec<_> = good.iter().copied().filter(|(n, _)| *n != name).collect();
        v.push((name, value));
        v
    };
    let cases: &[(&str, &str)] = &[
        (PUBLIC_ORIGIN, ""),
        (PUBLIC_ORIGIN, " "),
        (PUBLIC_ORIGIN, "meldframe.example"),
        (PUBLIC_ORIGIN, "https://meldframe.example/"),
        (PUBLIC_ORIGIN, "https://meldframe.example/mcp"),
        (PUBLIC_ORIGIN, "https://meldframe.example?x=1"),
        (PUBLIC_ORIGIN, "https://MELDFRAME.example"),
        (PUBLIC_ORIGIN, "https://user@meldframe.example"),
        (PUBLIC_ORIGIN, "http://meldframe.example"),
        (PUBLIC_ORIGIN, "https://meldframe.example:443"),
        (PUBLIC_ORIGIN, "https://meldframe.example\r\nX-Evil: 1"),
        (PUBLIC_ORIGIN, "https://intranet"),
        (OIDC_ISSUER, ""),
        (OIDC_ISSUER, "gatehouse.example"),
        (OIDC_ISSUER, "http://gatehouse.example"),
        (OIDC_ISSUER, "https://gatehouse.example?x=1"),
        (TIER_SCOPES, ""),
        (TIER_SCOPES, "Required"),
        (TIER_SCOPES, "on"),
        (TIER_SCOPES, " off"),
        (TIER_SCOPES, "off,required"),
    ];
    for (name, value) in cases {
        let e = lookup(&with(name, value)).unwrap_err();
        assert!(e.contains(name), "{name}={value:?}: {e}");
    }
}

/// A value that is wrong is never copied into the message: an address can hold a name the operator does not want in a
/// log, and a message that repeated it would be one more place for it.
#[test]
fn an_error_repeats_nothing_of_the_value() {
    for (name, secret) in [
        (PUBLIC_ORIGIN, "https://sekret-host.example/sekret-path"),
        (OIDC_ISSUER, "ftp://sekret-issuer.example"),
        (TIER_SCOPES, "sekret-switch"),
    ] {
        let mut pairs = vec![(PUBLIC_ORIGIN, ORIGIN), (OIDC_ISSUER, ISSUER)];
        pairs.retain(|(n, _)| *n != name);
        pairs.push((name, secret));
        let e = lookup(&pairs).unwrap_err();
        assert!(!e.contains("sekret"), "{name}: {e}");
    }
}

#[test]
fn the_process_environment_with_nothing_set_is_no_resource() {
    // The test process sets none of the three (and `from_env` reads only them).
    for name in [PUBLIC_ORIGIN, OIDC_ISSUER, TIER_SCOPES] {
        assert!(
            std::env::var_os(name).is_none(),
            "{name} leaks into the test run"
        );
    }
    assert!(Protected::from_env().unwrap().is_none());
}
