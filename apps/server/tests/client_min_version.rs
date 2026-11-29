//! The minimum client version (E8.1.8): a server may set the least version a kind of client must state in the
//! `X-Meldframe-Client-Version` header. The kind comes from the credential and the version is only what the client
//! says it is, so the minimum is asked of the kinds that have one and of no other, and a client that has to state a
//! version and states none, or something unreadable, is turned away like one that is too old. The real server behind
//! a real listener, real sockets.

mod client_support;

use client_support::*;
use meldframe_host::{AcceptedKinds, MinVersions};
use meldframe_http::Rate;
use std::net::SocketAddr;

const HEADER: &str = "x-meldframe-client-version";

/// The server with `min` as `MELDFRAME_MIN_CLIENT_VERSION` writes it, and every kind accepted.
async fn serve(min: &str) -> SocketAddr {
    serve_with(|c| c.min_client_versions = MinVersions::parse(min).unwrap()).await
}

/// What the refusal of an old build says on every transport: the stable code, 403, never retryable, an English
/// message that tells the person to update and names the build and the minimum.
fn assert_too_old(got: &Answer, claimed: &str, min: &str, what: &str) {
    let (status, body) = got;
    assert_eq!(*status, 403, "{what}: {body}");
    let e = &body["error"];
    assert_eq!(e["code"], "client_too_old", "{what}: {body}");
    assert_eq!(e["retryable"], false, "{what}");
    let message = e["message"].as_str().unwrap_or_default();
    assert!(message.contains("update"), "{what}: {message}");
    assert!(
        message.contains(min),
        "{what}: names the minimum: {message}"
    );
    assert!(
        message.contains(claimed),
        "{what}: names the build: {message}"
    );
}

/// The refusal when no readable version came: it names the minimum and what to send, and never repeats the claim.
fn assert_needs_version(got: &Answer, min: &str, claim: &str, what: &str) {
    let (status, body) = got;
    assert_eq!(*status, 403, "{what}: {body}");
    let e = &body["error"];
    assert_eq!(e["code"], "client_too_old", "{what}: {body}");
    assert_eq!(e["retryable"], false, "{what}");
    let message = e["message"].as_str().unwrap_or_default();
    assert!(message.contains("update"), "{what}: {message}");
    assert!(message.contains(min), "{what}: {message}");
    assert!(
        message.contains("X-Meldframe-Client-Version"),
        "{what}: {message}"
    );
    assert!(
        claim.is_empty() || !message.contains(claim),
        "{what}: the claim is not echoed: {message}"
    );
}

#[tokio::test]
async fn a_desktop_build_below_the_minimum_is_refused_on_every_transport() {
    let addr = serve("desktop=0.3.0").await;
    let old = [(HEADER, "0.2.9")];
    assert_too_old(
        &rest(addr, DESKTOP, &old, "").await,
        "0.2.9",
        "0.3.0",
        "REST",
    );
    assert_too_old(
        &snapshot_with(addr, DESKTOP, &old).await,
        "0.2.9",
        "0.3.0",
        "snapshot",
    );
    assert_too_old(
        &mcp_post(addr, DESKTOP, &old).await,
        "0.2.9",
        "0.3.0",
        "MCP",
    );
    for path in ["/v1/ws", "/v1/live/file_a"] {
        let got = socket(addr, path, DESKTOP, &old)
            .await
            .map(|_| ())
            .unwrap_err();
        assert_too_old(&got, "0.2.9", "0.3.0", path);
    }
    // A number below the minimum is judged as a number: 0.10.0 is above 0.3.0 where text would put it below.
    assert_eq!(rest(addr, DESKTOP, &[(HEADER, "0.10.0")], "").await.0, 200);
    // The refusals wrote nothing; the one write above is the only node.
    let seen = snapshot_with(addr, DESKTOP, &[(HEADER, "0.3.0")]).await;
    assert_eq!(seen.0, 200, "{}", seen.1);
    assert_eq!(seen.1["nodes"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn a_build_at_or_above_the_minimum_is_served_on_every_transport() {
    let addr = serve("desktop=0.3.0").await;
    for version in ["0.3.0", "0.3.1", "0.4.0", "1.0.0", "12.0.0"] {
        let ok = [(HEADER, version)];
        assert_eq!(rest(addr, DESKTOP, &ok, "").await.0, 200, "{version}");
        assert_eq!(snapshot_with(addr, DESKTOP, &ok).await.0, 200, "{version}");
        assert_eq!(mcp_post(addr, DESKTOP, &ok).await.0, 200, "{version}");
        let mut submit = socket(addr, "/v1/ws", DESKTOP, &ok)
            .await
            .map_err(|a| a.1)
            .unwrap();
        assert_eq!(submit_status(&mut submit).await, 200, "{version}");
        let mut live = socket(addr, "/v1/live/file_a", DESKTOP, &ok)
            .await
            .map_err(|a| a.1)
            .unwrap();
        assert_eq!(
            next_json(&mut live).await["type"],
            "subscribed",
            "{version}"
        );
    }
}

#[tokio::test]
async fn a_desktop_that_states_no_readable_version_is_refused_without_echoing_what_it_sent() {
    let addr = serve("desktop=0.3.0").await;
    assert_needs_version(
        &rest(addr, DESKTOP, &[], "").await,
        "0.3.0",
        "",
        "REST, none",
    );
    assert_needs_version(
        &mcp_post(addr, DESKTOP, &[]).await,
        "0.3.0",
        "",
        "MCP, none",
    );
    for claim in ["", "0.2", "latest", "v0.3.0", "0.3.0-rc1", "9999999999.0.0"] {
        let sent = [(HEADER, claim)];
        let what = format!("{claim:?}");
        assert_needs_version(&rest(addr, DESKTOP, &sent, "").await, "0.3.0", claim, &what);
        assert_needs_version(&mcp_post(addr, DESKTOP, &sent).await, "0.3.0", claim, &what);
        let got = socket(addr, "/v1/live/file_a", DESKTOP, &sent)
            .await
            .map(|_| ())
            .unwrap_err();
        assert_needs_version(&got, "0.3.0", claim, &what);
    }
    // Two headers are not one claim: a client cannot pass by sending a good one next to a bad one, or the reverse.
    let two = [(HEADER, "9.9.9"), (HEADER, "0.1.0")];
    assert_needs_version(
        &rest(addr, DESKTOP, &two, "").await,
        "0.3.0",
        "",
        "two headers",
    );
    assert_needs_version(
        &mcp_post(addr, DESKTOP, &two).await,
        "0.3.0",
        "",
        "two on MCP",
    );
}

#[tokio::test]
async fn a_kind_with_no_minimum_is_not_asked_for_a_version_and_a_claim_changes_nothing_for_it() {
    let addr = serve("desktop=0.3.0").await;
    // A web and an agent credential: no header, a good one, a bad one and one that is too old for a desktop.
    for token in [WEB, AGENT] {
        for claim in [
            None,
            Some("1.0.0"),
            Some("0.0.1"),
            Some("rubbish"),
            Some(""),
        ] {
            let sent: Vec<(&str, &str)> = claim.map(|c| (HEADER, c)).into_iter().collect();
            assert_eq!(
                rest(addr, token, &sent, "").await.0,
                200,
                "{token} {claim:?}"
            );
            assert_eq!(
                mcp_post(addr, token, &sent).await.0,
                200,
                "{token} {claim:?}"
            );
            let mut live = socket(addr, "/v1/live/file_a", token, &sent)
                .await
                .map_err(|a| a.1)
                .unwrap();
            assert_eq!(next_json(&mut live).await["type"], "subscribed");
        }
    }
    // A server that sets no minimum asks no kind for a version, desktop included.
    let addr = serve_with(|_| {}).await;
    assert_eq!(rest(addr, DESKTOP, &[], "").await.0, 200);
    assert_eq!(mcp_post(addr, DESKTOP, &[(HEADER, "junk")]).await.0, 200);
}

#[tokio::test]
async fn the_minimum_is_of_the_kind_of_the_credential_never_of_a_claim() {
    // A desktop that claims to be web, or to be a high version in another header, is still judged as a desktop.
    let addr = serve("desktop=0.3.0").await;
    let forged = [
        (HEADER, "0.1.0"),
        ("x-meldframe-client-kind", "web"),
        ("user-agent", "Mozilla/5.0"),
        ("x-client-version", "9.9.9"),
    ];
    assert_too_old(
        &rest(addr, DESKTOP, &forged, "?kind=web").await,
        "0.1.0",
        "0.3.0",
        "REST",
    );
    assert_too_old(
        &mcp_post(addr, DESKTOP, &forged).await,
        "0.1.0",
        "0.3.0",
        "MCP",
    );
    // A web credential under a web minimum is held to it, and a high claim in the header of another kind adds nothing.
    let addr = serve("web=2.0.0").await;
    assert_too_old(
        &rest(addr, WEB, &[(HEADER, "1.9.9")], "").await,
        "1.9.9",
        "2.0.0",
        "web",
    );
    assert_eq!(rest(addr, WEB, &[(HEADER, "2.0.0")], "").await.0, 200);
    assert_eq!(
        rest(addr, DESKTOP, &[], "").await.0,
        200,
        "desktop has no minimum here"
    );
}

#[tokio::test]
async fn a_kind_the_server_refuses_is_refused_as_that_kind_before_its_version_is_read() {
    let addr = serve_with(|c| {
        c.client_kinds = AcceptedKinds::parse("web,agent").unwrap();
        c.min_client_versions = MinVersions::parse("desktop=0.3.0").unwrap();
    })
    .await;
    let got = rest(addr, DESKTOP, &[(HEADER, "0.1.0")], "").await;
    assert_eq!(got.1["error"]["code"], "client_kind_refused", "{}", got.1);
}

#[tokio::test]
async fn a_refusal_spends_no_budget_of_the_principal() {
    // One principal may make two calls, and then waits: refusals in between must not take from those two.
    let addr = serve_with(|c| {
        c.min_client_versions = MinVersions::parse("desktop=0.3.0").unwrap();
        c.per_principal = Rate {
            burst: 2,
            per_second: 1,
        };
    })
    .await;
    for _ in 0..6 {
        assert_too_old(
            &rest(addr, DESKTOP, &[(HEADER, "0.2.0")], "").await,
            "0.2.0",
            "0.3.0",
            "old",
        );
        assert_needs_version(&rest(addr, DESKTOP, &[], "").await, "0.3.0", "", "none");
    }
    let ok = [(HEADER, "0.3.0")];
    assert_eq!(rest(addr, DESKTOP, &ok, "").await.0, 200);
    assert_eq!(rest(addr, DESKTOP, &ok, "").await.0, 200);
    // The budget is real: the third call is the one that waits, and it is a rate limit, not a version refusal.
    let third: Answer = rest(addr, DESKTOP, &ok, "").await;
    assert_eq!(third.0, 429, "{}", third.1);
    // Another credential of the same server is untouched by all of it.
    assert_eq!(rest(addr, WEB, &[], "").await.0, 200);
}
