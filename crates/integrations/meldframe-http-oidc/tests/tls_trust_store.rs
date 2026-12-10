//! A host with no CA certificates: the client cannot be made, and the error says what to install. The environment is
//! set on a child process (a copy of this test binary that runs one test), because setting a variable in a process that
//! runs tests side by side is not sound. Linux only: the platform verifier reads `SSL_CERT_FILE` and `SSL_CERT_DIR`
//! there; the other platforms have their own stores.
#![cfg(target_os = "linux")]

mod common;

use common::*;
use meldframe_http_oidc::SettingsError;
use std::process::Command;

const CHILD: &str = "MELDFRAME_TEST_NO_CA_CHILD";

/// The child: a client of an `https` issuer, with no root of its own, in an environment with no CA store.
#[test]
fn the_child_that_runs_with_no_ca_store() {
    if std::env::var(CHILD).is_err() {
        return; // a plain run of the test binary: nothing to do
    }
    let time = Time::at(NOW);
    let settings = settings_for("https://idp.example.com/api/auth");
    let error = meldframe_http_oidc::OidcClient::new(settings, time.clock())
        .expect_err("no store, no client");
    assert_eq!(error, SettingsError::NoCaCertificates);
    let words = error.to_string();
    for needed in [
        "CA certificates",
        "ca-certificates",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ] {
        assert!(words.contains(needed), "{needed} missing from: {words}");
    }
}

#[test]
fn a_host_with_no_ca_certificates_is_told_to_install_them() {
    let exe = std::env::current_exe().unwrap();
    let nowhere = std::env::temp_dir().join("meldframe-no-such-ca-store");
    let status = Command::new(exe)
        .args([
            "--exact",
            "the_child_that_runs_with_no_ca_store",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("SSL_CERT_FILE", nowhere.join("ca.pem"))
        .env("SSL_CERT_DIR", &nowhere)
        .status()
        .expect("the child runs");
    assert!(status.success(), "the child failed: {status:?}");
}
