//! The client over TLS (ADR-0022 slice 10, owner question 10): a provider behind a good chain is read, and one whose
//! certificate is wrong in any way is refused before a byte of the request is sent, with the one stable code and none
//! of the provider's words. Each provider is a stub that speaks TLS with a certificate a throwaway authority signed
//! (`common::tls`); the client trusts that authority and nothing else of the test's making.

mod common;

use common::stub::{self, Stub};
use common::tls::{self, Pki, Validity};
use common::*;
use meldframe_http_oidc::{Cause, OidcError, Refusal, Settings, SettingsError};
use serde_json::json;
use std::net::{IpAddr, Ipv4Addr};

const HOST: &str = "idp.example.com";

/// A stub provider on TLS: the good discovery document for its own address, and a token endpoint that refuses every
/// code (`invalid_grant`), which is a whole answer a `POST` can be shown to have got.
async fn tls_provider(host: &str, identity: &tls::Identity) -> Stub {
    Stub::start_tls(host, identity, |issuer| {
        let issuer = issuer.to_owned();
        Box::new(move |req| match req.path.as_str() {
            "/.well-known/openid-configuration" => {
                stub::json(200, &discovery_doc(&issuer).to_string())
            }
            "/token" => stub::json(400, &json!({"error": "invalid_grant"}).to_string()),
            _ => stub::reply(404, &[], b""),
        })
    })
    .await
}

/// A client of `stub` (called by `host`) that trusts `roots` and reaches loopback for the name.
fn client_of(stub: &Stub, host: &str, roots: &[Vec<u8>], time: &Time) -> OidcClient {
    let mut settings = settings_for(&stub.issuer)
        .pin_address(host, IpAddr::V4(Ipv4Addr::LOCALHOST))
        .expect("a name to pin");
    for root in roots {
        settings = settings.trust_root_der(root).expect("a root");
    }
    client_with(settings, time)
}

use meldframe_http_oidc::OidcClient;

#[tokio::test]
async fn a_provider_behind_a_good_chain_is_read_and_a_post_gets_through() {
    let pki = Pki::new("the test authority");
    let provider = tls_provider(HOST, &pki.leaf(&[HOST], Validity::Good)).await;
    let time = Time::at(NOW);
    let client = client_of(&provider, HOST, &[pki.root_der()], &time);
    let found = client.discovery().await.expect("a document over TLS");
    assert_eq!(found.token_endpoint(), provider.url("/token"));
    assert!(provider.url("/token").starts_with("https://"));

    // A form `POST` with the client secret in `Authorization: Basic` goes through the same connection rules.
    let redeemed = offline_redeemed(&provider.issuer, NOW);
    let error = err(client.sign_in("a-code", &redeemed).await);
    assert_eq!(error, refused(Refusal::InvalidGrant));
    let posted = provider
        .requests()
        .into_iter()
        .find(|r| r.path == "/token")
        .expect("the POST reached the provider");
    assert!(
        posted
            .header("authorization")
            .is_some_and(|h| h.starts_with("Basic "))
    );
}

/// The refusal a bad certificate comes to: the provider is unreachable for the purposes of the app (a 503, retryable),
/// the code names TLS, and no request was sent.
fn is_tls_refusal(error: &OidcError, provider: &Stub) {
    assert_eq!(*error, OidcError::Unavailable(Cause::Tls), "{error:?}");
    assert_eq!(error.refusal(), Some("unavailable"));
    assert_eq!(provider.count(), 0, "no request is sent on a refused chain");
    for text in [format!("{error}"), format!("{error:?}")] {
        for word in [
            "example",
            "certificate",
            "UnknownIssuer",
            "rustls",
            "127.0.0.1",
        ] {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }
}

#[tokio::test]
async fn a_certificate_nobody_vouches_for_is_refused() {
    let time = Time::at(NOW);
    // Self-signed, and the client trusts no root of the test: only the system's, which has never heard of it.
    let provider = tls_provider(HOST, &tls::self_signed(&[HOST])).await;
    let client = client_of(&provider, HOST, &[], &time);
    is_tls_refusal(&err(client.discovery().await), &provider);

    // Signed by an authority the client was not told about.
    let stranger = Pki::new("a stranger");
    let known = Pki::new("the one the client knows");
    let provider = tls_provider(HOST, &stranger.leaf(&[HOST], Validity::Good)).await;
    let client = client_of(&provider, HOST, &[known.root_der()], &time);
    is_tls_refusal(&err(client.discovery().await), &provider);
}

#[tokio::test]
async fn a_certificate_for_another_name_is_refused() {
    let pki = Pki::new("the test authority");
    let provider = tls_provider(HOST, &pki.leaf(&["other.example.com"], Validity::Good)).await;
    let time = Time::at(NOW);
    let client = client_of(&provider, HOST, &[pki.root_der()], &time);
    is_tls_refusal(&err(client.discovery().await), &provider);
}

#[tokio::test]
async fn a_certificate_that_is_over_or_not_yet_valid_is_refused() {
    let pki = Pki::new("the test authority");
    let time = Time::at(NOW);
    for validity in [Validity::Expired, Validity::NotYet] {
        let provider = tls_provider(HOST, &pki.leaf(&[HOST], validity)).await;
        let client = client_of(&provider, HOST, &[pki.root_der()], &time);
        is_tls_refusal(&err(client.discovery().await), &provider);
    }
}

#[tokio::test]
async fn a_refused_chain_is_refused_for_every_call_not_only_the_first() {
    let pki = Pki::new("the test authority");
    let provider = tls_provider(HOST, &pki.leaf(&["other.example.com"], Validity::Good)).await;
    let time = Time::at(NOW);
    let client = client_of(&provider, HOST, &[pki.root_der()], &time);
    let redeemed = offline_redeemed(&provider.issuer, NOW);
    // The sign-in needs the discovery document first, so it is refused there; the token endpoint never sees the code.
    let error = err(client.sign_in("a-code", &redeemed).await);
    assert_eq!(error, OidcError::Unavailable(Cause::Tls));
    assert_eq!(provider.count(), 0);
}

#[tokio::test]
async fn a_server_that_speaks_plain_http_on_an_https_address_is_no_provider() {
    // The stub here is a plain-text server: the TLS hello of the client is not a request, so nothing is ever answered.
    let plain = Stub::start_with(|_| Box::new(|_| stub::json(200, "{}"))).await;
    let https = plain.issuer.replacen("http://", "https://", 1);
    let host_port = https.trim_start_matches("https://");
    let issuer = format!("https://{HOST}:{}", host_port.rsplit(':').next().unwrap());
    let settings = settings_for(&issuer)
        .pin_address(HOST, IpAddr::V4(Ipv4Addr::LOCALHOST))
        .unwrap();
    let time = Time::at(NOW);
    let error = err(client_with(settings, &time).discovery().await);
    assert!(
        matches!(
            error,
            OidcError::Unavailable(Cause::Tls | Cause::Unreachable | Cause::Timeout)
        ),
        "{error:?}"
    );
    assert_eq!(plain.count(), 0, "no request was read from a TLS hello");
}

#[tokio::test]
async fn a_redirect_from_https_to_http_is_never_followed() {
    let pki = Pki::new("the test authority");
    // A plain http server stands where the redirect points; it must never be asked.
    let target = Stub::start(|_| stub::json(200, "{}")).await;
    let location = target.url("/.well-known/openid-configuration");
    let provider = Stub::start_tls(HOST, &pki.leaf(&[HOST], Validity::Good), move |_| {
        let location = location.clone();
        Box::new(move |_| stub::reply(302, &[("Location", &location)], b""))
    })
    .await;
    let time = Time::at(NOW);
    let client = client_of(&provider, HOST, &[pki.root_der()], &time);
    let error = err(client.discovery().await);
    assert_eq!(error, OidcError::Unavailable(Cause::Redirect));
    assert_eq!(provider.count(), 1);
    assert_eq!(
        target.count(),
        0,
        "the address the redirect names is not asked"
    );
}

#[test]
fn an_https_issuer_with_a_name_is_accepted_and_every_other_https_address_is_not() {
    let ok = |issuer: &str| Settings::new(issuer, WEB, SECRET, REDIRECT);
    for good in [
        "https://identity.azfirazka.com/api/auth",
        "https://gatehouse-labs.azfirazka.com/api/auth",
        "https://idp.example.com",
        "https://idp.example.com/",
        "https://idp.example.com:8443/api/auth",
        "https://xn--idp-9ma.example.com/tenant",
    ] {
        assert!(ok(good).is_ok(), "{good}");
    }
    for bad in [
        // An address, not a name.
        "https://127.0.0.1",
        "https://127.0.0.1:8443/api/auth",
        "https://[::1]",
        "https://[2001:db8::1]/",
        "https://10.0.0.1/",
        "https://0x7f000001/",
        "https://2130706433/",
        "https://idp.example.com.1/",
        // One label, or an empty one.
        "https://localhost",
        "https://localhost:8443",
        "https://idp",
        "https://idp.example.com./",
        "https://.example.com",
        "https://idp..example.com",
        // Not in the plain form of a name.
        "https://IDP.example.com",
        "https://idp_1.example.com",
        "https://idp.example.com:0",
        "https://idp.example.com:99999",
        "https://idp.example.com:08443",
        "https://idp.example.com:",
        // Something in front of the host, or behind the path.
        "https://user@idp.example.com",
        "https://user:password@idp.example.com",
        "https://idp.example.com:443@evil.example.net",
        "https://idp.example.com?x=1",
        "https://idp.example.com/api/auth?x=1",
        "https://idp.example.com/api/auth#top",
        "https://idp.example.com/a b",
        "https://idp.example.com/%2e%2e/",
        "https://idp.example.com/../x",
        "https://idp.example.com\\@evil.example.net",
        "https:///api/auth",
        "https://",
        // The wrong scheme.
        "http://idp.example.com",
        "http://identity.azfirazka.com/api/auth",
        "ftp://idp.example.com",
        "wss://idp.example.com",
        "HTTPS://idp.example.com",
        " https://idp.example.com",
        "https://idp.example.com ",
    ] {
        assert_eq!(ok(bad).unwrap_err(), SettingsError::Issuer, "{bad:?}");
    }
}

#[test]
fn a_name_that_looks_local_is_an_ordinary_name_and_only_the_bare_localhost_is_refused() {
    // Deliberate: the address rule refuses an IP address and the one-label `localhost`, and nothing else by meaning. A
    // name under `.localhost`, `.local`, `.internal`, `.home.arpa` or a service that resolves to a local address
    // (`127.0.0.1.nip.io`) passes, because a deployment with a private authority and `pin_address` may need such a name;
    // what keeps it from being any host is the certificate chain and the name, checked on every connection. If this
    // is ever changed to refuse the reserved suffixes, this test and the words of AGENTS.md and ADR-0022 change with it.
    let ok = |issuer: &str| Settings::new(issuer, WEB, SECRET, REDIRECT);
    for name in [
        "https://a.localhost",
        "https://idp.local",
        "https://idp.internal/api/auth",
        "https://gatehouse.home.arpa",
        "https://127.0.0.1.nip.io",
    ] {
        assert!(ok(name).is_ok(), "{name}");
    }
    for name in ["https://localhost", "https://localhost:8443/api/auth"] {
        assert_eq!(ok(name).unwrap_err(), SettingsError::Issuer, "{name}");
    }
}

#[test]
fn the_pinned_name_and_the_extra_root_are_held_to_rules_of_their_own() {
    let base = || settings_for("https://idp.example.com/api/auth");
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    for host in [
        "localhost",
        "127.0.0.1",
        "IDP.example.com",
        "",
        "idp.example.com:443",
        "a b.example.com",
    ] {
        assert_eq!(
            base().pin_address(host, ip).unwrap_err(),
            SettingsError::PinnedHost,
            "{host:?}"
        );
    }
    assert!(base().pin_address("idp.example.com", ip).is_ok());
    assert_eq!(
        base().trust_root_der(&[]).unwrap_err(),
        SettingsError::TrustRoot
    );
    assert_eq!(
        base()
            .trust_root_der(&vec![0u8; 16 * 1024 + 1])
            .unwrap_err(),
        SettingsError::TrustRoot
    );
    let mut many = base();
    for _ in 0..4 {
        many = many.trust_root_der(&[1, 2, 3]).unwrap();
    }
    assert_eq!(
        many.trust_root_der(&[1, 2, 3]).unwrap_err(),
        SettingsError::TrustRoot
    );
}

#[test]
fn bytes_that_are_no_certificate_make_no_client() {
    let settings = settings_for("https://idp.example.com/api/auth")
        .trust_root_der(b"not a certificate")
        .unwrap();
    let time = Time::at(NOW);
    assert!(OidcClient::new(settings, time.clock()).is_err());
}

#[test]
fn the_client_has_no_way_to_skip_a_check_of_the_certificate() {
    // An honesty aid, not a proof: a text scan of the source and the manifest for the names of the switches that turn a
    // certificate or a name check off. It does not see a switch reached under another name (a macro, a trait object a
    // dependency hands back), and the behaviour is held by the tests above (a wrong chain, name and date are refused).
    // A new name on this list is a decision for the owner, not an edit.
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut seen = 0;
    let mut stack = vec![src];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
                    for banned in [
                        "danger_accept",
                        "tls_danger",
                        "danger",
                        "NoVerifier",
                        "dangerous()",
                        "with_custom_certificate_verifier",
                        "https_only(false)",
                        "native_tls",
                        "tls_built_in_root_certs(false)",
                        "use_preconfigured_tls",
                        "ServerCertVerifier",
                        "tls_certs_only",
                    ] {
                        assert!(
                            !line.contains(banned),
                            "{banned} in {}: {line}",
                            path.display()
                        );
                    }
                }
                seen += 1;
            }
        }
    }
    assert!(seen > 10, "the scan read the source ({seen} files)");

    // The manifest: no other TLS stack, and no feature of a dependency that names a way round the checks.
    let manifest = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
    )
    .unwrap();
    for line in manifest
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
    {
        for banned in ["native-tls", "default-tls", "danger", "rustls-no-provider"] {
            assert!(!line.contains(banned), "{banned} in Cargo.toml: {line}");
        }
    }
}
