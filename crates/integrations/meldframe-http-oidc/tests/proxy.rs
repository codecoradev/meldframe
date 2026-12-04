//! The client ignores the proxy settings of the environment. The environment is set on a child process (a copy of this
//! test binary that runs one test), because setting a variable in a process that runs tests side by side is not sound.

mod common;

use common::stub::{self, Stub};
use common::*;
use std::process::Command;

const CHILD: &str = "MELDFRAME_TEST_PROXY_CHILD";

/// The child: a client of the issuer named in the environment asks for its discovery document.
#[tokio::test]
async fn the_child_that_runs_with_a_proxy_in_its_environment() {
    let Ok(issuer) = std::env::var(CHILD) else {
        return; // a plain run of the test binary: nothing to do
    };
    let time = Time::at(NOW);
    let found = client(&issuer, &time).discovery().await;
    assert!(found.is_ok(), "{found:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_client_does_not_send_its_requests_through_a_proxy_of_the_environment() {
    // The "proxy": anything that reaches it is a request that left by the proxy.
    let proxy = Stub::start(|_| stub::reply(502, &[], b"")).await;
    let served = Served::start(&[meldframe_fake_idp::Key::A]).await;
    let proxy_url = proxy.issuer.clone();
    let issuer = served.issuer().to_owned();
    let exe = std::env::current_exe().unwrap();
    let status = tokio::task::spawn_blocking(move || {
        Command::new(exe)
            .args([
                "--exact",
                "the_child_that_runs_with_a_proxy_in_its_environment",
                "--nocapture",
            ])
            .env(CHILD, issuer)
            .env("HTTP_PROXY", &proxy_url)
            .env("http_proxy", &proxy_url)
            .env("ALL_PROXY", &proxy_url)
            .env("all_proxy", &proxy_url)
            .env("HTTPS_PROXY", &proxy_url)
            .env("https_proxy", &proxy_url)
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .status()
            .expect("the child runs")
    })
    .await
    .unwrap();
    assert!(status.success(), "the child failed: {status:?}");
    assert_eq!(proxy.count(), 0, "a request went to the proxy");
    assert_eq!(
        served.stub.count_of("/.well-known/openid-configuration"),
        1,
        "the provider was asked directly"
    );
}
