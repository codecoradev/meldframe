//! ADR-0022, slices 15b and 13a: the real binary reads the protected resource from the environment at start, serves the
//! document and the challenge it describes, and stops with a message that names the variable when the configuration is
//! half or wrong. Since slice 13a the resource comes with the sign-in client (`MELDFRAME_OIDC_CLIENT_ID` and a secret),
//! and the provider's address is a loopback `http` one in these tests (an `https` issuer is for a DNS name and is checked
//! with TLS; the client's own tests run that against a stub).
//! Real process, real socket; the environment of the process is cleared first.

mod server_process;

use server_process::*;

const DOC_PATH: &str = "/.well-known/oauth-protected-resource/mcp";
/// The sign-in client the binary needs beside the origin and the issuer; nothing here is a real secret.
const CLIENT: [(&str, &str); 2] = [
    ("MELDFRAME_OIDC_CLIENT_ID", "meldframe-web"),
    (
        "MELDFRAME_OIDC_CLIENT_SECRET",
        "test-secret-0123456789abcdef",
    ),
];
const ISSUER: &str = "http://127.0.0.1:9";
const SCOPES: &str = "offline_access meldframe:read meldframe:change meldframe:delete";

#[tokio::test]
async fn the_binary_serves_the_document_and_the_challenge_its_environment_describes() {
    let mut vars = vec![
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", ISSUER),
        ("MELDFRAME_TIER_SCOPES", "required"),
    ];
    vars.extend(CLIENT);
    let run = start(&vars);
    assert!(
        run.lines
            .contains(&"mcp resource https://meldframe.example/mcp".to_owned()),
        "{:?}",
        run.lines
    );
    assert!(
        run.lines
            .contains(&format!("mcp metadata https://meldframe.example{DOC_PATH}")),
        "{:?}",
        run.lines
    );
    // No line of the start carries a token.
    assert!(
        run.lines.iter().all(|l| !l.contains(TOKEN)),
        "{:?}",
        run.lines
    );

    let (status, headers, body) = get(&run, DOC_PATH, &[]).await;
    assert_eq!(status, 200);
    assert_eq!(header(&headers, "content-type"), Some("application/json"));
    let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(doc["resource"], "https://meldframe.example/mcp");
    assert_eq!(doc["authorization_servers"], serde_json::json!([ISSUER]));
    assert_eq!(
        doc["scopes_supported"],
        serde_json::json!([
            "offline_access",
            "meldframe:read",
            "meldframe:change",
            "meldframe:delete"
        ])
    );
    // The root form is the same bytes, and a request that names another host changes none of it.
    let (s2, _, b2) = get(&run, "/.well-known/oauth-protected-resource", &[]).await;
    assert_eq!((s2, &b2), (200, &body));
    let evil = [
        ("x-forwarded-host", "evil.example"),
        ("forwarded", "host=evil.example;proto=http"),
    ];
    let (s3, h3, b3) = get(&run, DOC_PATH, &evil).await;
    assert_eq!((s3, &b3), (200, &body));
    assert!(!format!("{h3:?}").contains("evil"));

    // The 401 of /mcp names the document, in the configured words, whatever host the request used.
    let (status, headers, _) = post_mcp(&run, &evil).await;
    assert_eq!(status, 401);
    assert_eq!(
        header(&headers, "www-authenticate"),
        Some(
            format!(
                "Bearer resource_metadata=\"https://meldframe.example{DOC_PATH}\", scope=\"{SCOPES}\""
            )
            .as_str()
        )
    );
}

#[tokio::test]
async fn the_tiers_stay_out_of_the_scope_unless_asked_for() {
    for tiers in [None, Some("off")] {
        let mut vars = vec![
            ("MELDFRAME_PUBLIC_ORIGIN", "http://127.0.0.1:8080"),
            ("MELDFRAME_OIDC_ISSUER", "http://127.0.0.1:9000"),
        ];
        vars.extend(CLIENT);
        if let Some(t) = tiers {
            vars.push(("MELDFRAME_TIER_SCOPES", t));
        }
        let run = start(&vars);
        let (status, _, body) = get(&run, DOC_PATH, &[]).await;
        assert_eq!(status, 200, "{tiers:?}");
        let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(doc["resource"], "http://127.0.0.1:8080/mcp");
        assert_eq!(
            doc["scopes_supported"],
            serde_json::json!(["offline_access"]),
            "{tiers:?}"
        );
        let (_, headers, _) = post_mcp(&run, &[]).await;
        let challenge = header(&headers, "www-authenticate").unwrap();
        assert!(!challenge.contains("scope="), "{challenge}");
        assert!(
            challenge.contains("resource_metadata=\"http://127.0.0.1:8080/"),
            "{challenge}"
        );
    }
}

#[tokio::test]
async fn with_nothing_set_there_is_no_resource_and_the_challenge_is_the_bare_scheme() {
    let run = start(&[]);
    assert!(
        run.lines.iter().all(|l| !l.starts_with("mcp ")),
        "{:?}",
        run.lines
    );
    let (status, headers, body) = get(&run, DOC_PATH, &[]).await;
    assert_eq!(status, 401, "{body}");
    assert_eq!(header(&headers, "www-authenticate"), Some("Bearer"));
    assert!(!body.contains("authorization_servers"));
    let (status, headers, _) = post_mcp(&run, &[]).await;
    assert_eq!(status, 401);
    assert_eq!(header(&headers, "www-authenticate"), Some("Bearer"));
}

#[test]
fn a_half_or_wrong_configuration_stops_the_start_and_names_the_variable() {
    let origin = "MELDFRAME_PUBLIC_ORIGIN";
    let issuer = "MELDFRAME_OIDC_ISSUER";
    let tiers = "MELDFRAME_TIER_SCOPES";
    let good_o = "https://meldframe.example";
    let good_i = "https://gatehouse.example";
    let cases: Vec<(Vec<(&str, &str)>, &str)> = vec![
        (vec![(origin, good_o)], issuer),
        (vec![(issuer, good_i)], origin),
        (vec![(tiers, "required")], tiers),
        (vec![(origin, ""), (issuer, good_i)], origin),
        (vec![(origin, good_o), (issuer, "")], issuer),
        (
            vec![(origin, "meldframe.example"), (issuer, good_i)],
            origin,
        ),
        (
            vec![(origin, "https://meldframe.example/"), (issuer, good_i)],
            origin,
        ),
        (
            vec![(origin, "https://meldframe.example/app"), (issuer, good_i)],
            origin,
        ),
        (
            vec![(origin, "https://Meldframe.Example"), (issuer, good_i)],
            origin,
        ),
        (
            vec![(origin, "https://user@meldframe.example"), (issuer, good_i)],
            origin,
        ),
        (
            vec![(origin, "http://meldframe.example"), (issuer, good_i)],
            origin,
        ),
        (
            vec![(origin, good_o), (issuer, "gatehouse.example")],
            issuer,
        ),
        (
            vec![(origin, good_o), (issuer, "http://gatehouse.example")],
            issuer,
        ),
        (
            vec![(origin, good_o), (issuer, "https://gatehouse.example/?x=1")],
            issuer,
        ),
        (
            vec![(origin, good_o), (issuer, "https://gatehouse.example#f")],
            issuer,
        ),
        (
            vec![(origin, good_o), (issuer, good_i), (tiers, "yes")],
            tiers,
        ),
        (vec![(origin, good_o), (issuer, good_i), (tiers, "")], tiers),
        (
            vec![(origin, good_o), (issuer, good_i), (tiers, "REQUIRED")],
            tiers,
        ),
    ];
    for (vars, named) in cases {
        let err = fails(&vars);
        assert!(err.contains(named), "{vars:?}: {err}");
        // The message names the variable and repeats no value the operator wrote.
        for (_, value) in &vars {
            if value.len() > 3 && ![good_o, good_i].contains(value) {
                assert!(!err.contains(value), "{vars:?}: {err}");
            }
        }
    }
}

/// ADR-0022, slice 13a: the sign-in configuration is all or nothing, and what is wrong in it is named by variable and
/// never repeated. An `https` issuer is for a name (the client checks its certificate); one that is an IP address is
/// refused.
#[test]
fn the_sign_in_client_is_needed_and_an_https_issuer_must_be_a_name() {
    let origin = ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example");
    let issuer = ("MELDFRAME_OIDC_ISSUER", ISSUER);
    let id = ("MELDFRAME_OIDC_CLIENT_ID", "meldframe-web");
    let secret = (
        "MELDFRAME_OIDC_CLIENT_SECRET",
        "test-secret-0123456789abcdef",
    );
    let https = ("MELDFRAME_OIDC_ISSUER", "https://203.0.113.7:8443");
    let file = ("MELDFRAME_OIDC_CLIENT_SECRET_FILE", "/no/such/file");
    let cases: Vec<(Vec<(&str, &str)>, &str)> = vec![
        (vec![origin, issuer], "MELDFRAME_OIDC_CLIENT_ID"),
        (vec![origin, issuer, id], "MELDFRAME_OIDC_CLIENT_SECRET"),
        (vec![origin, https, id, secret], "MELDFRAME_OIDC_ISSUER"),
        (
            vec![origin, issuer, id, secret, file],
            "MELDFRAME_OIDC_CLIENT_SECRET_FILE",
        ),
        (
            vec![origin, issuer, id, file],
            "MELDFRAME_OIDC_CLIENT_SECRET_FILE",
        ),
        (
            vec![origin, issuer, id, secret, ("MELDFRAME_SIGNUP", "everyone")],
            "MELDFRAME_SIGNUP",
        ),
        // A client with no origin and no issuer is half a configuration too.
        (vec![id, secret], "MELDFRAME_OIDC_CLIENT_ID"),
        (vec![("MELDFRAME_SIGNUP", "open")], "MELDFRAME_SIGNUP"),
    ];
    for (vars, named) in cases {
        let err = fails(&vars);
        assert!(err.contains(named), "{vars:?}: {err}");
        assert!(!err.contains("test-secret"), "{vars:?}: {err}");
        assert!(!err.contains("everyone"), "{vars:?}: {err}");
    }
}

/// With the whole configuration the binary starts, serves the sign-in route, and says nothing of the secret.
#[tokio::test]
async fn the_whole_configuration_starts_and_serves_the_sign_in_route() {
    let mut vars = vec![
        ("MELDFRAME_PUBLIC_ORIGIN", "http://127.0.0.1:8080"),
        ("MELDFRAME_OIDC_ISSUER", ISSUER),
        ("MELDFRAME_SIGNUP", "open"),
    ];
    vars.extend(CLIENT);
    let run = start(&vars);
    assert!(
        run.lines.iter().all(|l| !l.contains("test-secret")),
        "{:?}",
        run.lines
    );
    // No cookie: the session route answers 401, which proves the route is mounted (an unknown route is not 401).
    let (status, _, body) = get(&run, "/v1/session", &[]).await;
    assert_eq!(status, 401, "{body}");
}

/// CORS for a browser-based MCP client is off by default and on for exactly the origins the operator lists.
#[tokio::test]
async fn the_binary_answers_a_preflight_only_for_an_origin_the_operator_listed() {
    let claude = "https://claude.ai";
    let mut vars = vec![
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", ISSUER),
    ];
    vars.extend(CLIENT);
    async fn ask(port: u16, path: &str, origin: &str) -> (u16, Option<String>) {
        let r = reqwest::Client::new()
            .request(
                reqwest::Method::OPTIONS,
                format!("http://127.0.0.1:{port}{path}"),
            )
            .header("origin", origin)
            .header("access-control-request-method", "POST")
            .send()
            .await
            .unwrap();
        (
            r.status().as_u16(),
            r.headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok().map(str::to_owned)),
        )
    }
    // Unset: no preflight is answered for anyone.
    let plain = start(&vars);
    assert_eq!(ask(plain.port, "/mcp", claude).await.1, None);
    drop(plain);
    // Listed: the listed origin is echoed on `/mcp` and on the metadata, another gets nothing.
    let mut listed = vars.clone();
    listed.push(("MELDFRAME_MCP_CORS_ORIGINS", claude));
    let run = start(&listed);
    let echoed = Some(claude.to_owned());
    assert_eq!(ask(run.port, "/mcp", claude).await, (204, echoed.clone()));
    assert_eq!(ask(run.port, DOC_PATH, claude).await, (204, echoed));
    assert_eq!(ask(run.port, "/mcp", "https://evil.example").await.1, None);
    assert_eq!(ask(run.port, "/v1/session", claude).await.1, None);
}

#[test]
fn a_bad_cors_origin_list_stops_the_start_and_names_the_variable() {
    let mut vars = vec![
        ("MELDFRAME_PUBLIC_ORIGIN", "https://meldframe.example"),
        ("MELDFRAME_OIDC_ISSUER", ISSUER),
    ];
    vars.extend(CLIENT);
    for bad in ["*", "https://claude.ai/", "claude.ai", "https://Claude.ai"] {
        let mut v = vars.clone();
        v.push(("MELDFRAME_MCP_CORS_ORIGINS", bad));
        let message = fails(&v);
        assert!(
            message.contains("MELDFRAME_MCP_CORS_ORIGINS"),
            "{bad}: {message}"
        );
    }
}
