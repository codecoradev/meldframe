//! ADR-0022, slice 15b: a build without the `mcp` feature has no `/mcp` and so no protected resource. The variables
//! that describe it are not read, no metadata route exists and nothing about the resource is printed. Run it with
//! `cargo test -p meldframe-server --no-default-features --test agent_metadata_off`.
#![cfg(not(feature = "mcp"))]

mod server_process;

use server_process::*;

#[tokio::test]
async fn a_build_without_mcp_has_no_metadata_route_and_no_mcp_route() {
    let run = start(&[
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", "https://gatehouse.example"),
        ("MELDFRAME_TIER_SCOPES", "required"),
    ]);
    assert!(
        run.lines.iter().all(|l| !l.starts_with("mcp ")),
        "{:?}",
        run.lines
    );
    for path in [
        "/.well-known/oauth-protected-resource/mcp",
        "/.well-known/oauth-protected-resource",
        "/mcp",
    ] {
        let (status, headers, body) = get(&run, path, &[]).await;
        assert!(status == 404 || status == 401, "{path}: {status}");
        assert!(!body.contains("authorization_servers"), "{path}: {body}");
        assert!(!body.contains("meldframe.example"), "{path}: {body}");
        let challenge = header(&headers, "www-authenticate").unwrap_or("");
        assert!(
            !challenge.contains("resource_metadata"),
            "{path}: {challenge}"
        );
    }
}

/// With the tool surface compiled out there is nothing to protect, and a half configuration is not an error: the
/// variables belong to a feature this build does not have.
#[test]
fn the_variables_of_a_resource_this_build_does_not_have_do_not_stop_the_start() {
    let run = start(&[("MELDFRAME_PUBLIC_ORIGIN", "not an origin")]);
    assert!(run.lines.last().unwrap().starts_with("listening on "));
}
