//! ADR-0022, slices 15b and 13a: a build without the `mcp` feature has no `/mcp` and so no protected resource: no
//! metadata route exists and nothing about the resource is printed. The sign-in configuration is not an MCP matter, so
//! its variables are still read and a bad one still stops the start. Run it with
//! `cargo test -p meldframe-server --no-default-features --features dev-tokens --test agent_metadata_off`.
#![cfg(not(feature = "mcp"))]

mod server_process;

use server_process::*;

const CLIENT: [(&str, &str); 2] = [
    ("MELDFRAME_OIDC_CLIENT_ID", "meldframe-web"),
    (
        "MELDFRAME_OIDC_CLIENT_SECRET",
        "test-secret-0123456789abcdef",
    ),
];

#[tokio::test]
async fn a_build_without_mcp_has_no_metadata_route_and_no_mcp_route() {
    let mut vars = vec![
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", "http://127.0.0.1:9"),
        ("MELDFRAME_TIER_SCOPES", "required"),
    ];
    vars.extend(CLIENT);
    let run = start(&vars);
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

/// The variables of the sign-in configuration belong to the server and not to the tool surface: a bad one stops the
/// start in a build with no `mcp` too, naming the variable.
#[test]
fn the_sign_in_variables_are_read_in_a_build_without_mcp() {
    let err = fails(&[("MELDFRAME_PUBLIC_ORIGIN", "not an origin")]);
    assert!(err.contains("MELDFRAME_PUBLIC_ORIGIN"), "{err}");
}
