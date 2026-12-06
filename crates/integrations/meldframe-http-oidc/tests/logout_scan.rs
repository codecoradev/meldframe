//! Who may judge a logout token and end sessions for it (ADR-0022, slice 12): text only, over the source of the
//! repository. A logout token that anything accepted without the rules of `meldframe-oidc`, or a replay set that
//! another route kept for itself, would be a second back-channel route with its own gaps, so the calls are kept to the one
//! file that is that route. The same reading ends sessions by a logout (`end_for_logout`) only there.
//!
//! A convention with a check, not a seal: a call through an alias or a macro is not found, and a new route that
//! needs a logout token is a change to the lists here, which a reviewer reads.

use std::fs;
use std::path::{Path, PathBuf};

const BACKCHANNEL: &str = "crates/integrations/meldframe-http-oidc/src/signout/backchannel.rs";
const ROUTES: &str = "crates/integrations/meldframe-http-oidc/src/signout/routes.rs";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("the repository root")
}

/// The Rust source of the product: no test directory, no build output, none of the crates that define or fake what is
/// searched for.
fn product_source(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut stack = vec![
        root.join("crates"),
        root.join("apps"),
        root.join("frontends"),
    ];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "tests" | "node_modules" | ".git") {
                    stack.push(path);
                }
            } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if let Ok(text) = fs::read_to_string(&path) {
                    found.push((relative, text));
                }
            }
        }
    }
    found.sort();
    found
}

/// The files outside `homes` (a path prefix each) and outside `allowed` whose code, comments left out, names `needle`.
fn offenders(
    files: &[(String, String)],
    needle: &str,
    homes: &[&str],
    allowed: &[&str],
) -> Vec<String> {
    files
        .iter()
        .filter(|(path, _)| {
            !homes.iter().any(|h| path.starts_with(h)) && !allowed.contains(&path.as_str())
        })
        .filter(|(_, text)| {
            text.lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .any(|line| line.contains(needle))
        })
        .map(|(path, _)| path.clone())
        .collect()
}

#[test]
fn only_the_back_channel_route_verifies_a_logout_token() {
    let files = product_source(&root());
    assert!(
        files.len() > 500,
        "the walk found the source ({} files)",
        files.len()
    );
    let homes = [
        "crates/core/meldframe-oidc/",
        "crates/core/meldframe-fake-idp/",
    ];
    for (needle, allowed) in [
        ("verify_logout_token", vec![BACKCHANNEL]),
        ("AcceptedLogout", vec![BACKCHANNEL]),
        ("ReplaySet", vec![ROUTES]),
        ("LogoutRules", vec![BACKCHANNEL]),
    ] {
        let found = offenders(&files, needle, &homes, &allowed);
        assert!(found.is_empty(), "{needle} outside its route: {found:?}");
    }
}

#[test]
fn only_the_back_channel_route_ends_sessions_for_a_logout() {
    let files = product_source(&root());
    let homes = [
        "crates/core/meldframe-identity/",
        "crates/integrations/meldframe-identity-pg/",
    ];
    let found = offenders(&files, "end_for_logout", &homes, &[BACKCHANNEL]);
    assert!(
        found.is_empty(),
        "end_for_logout outside the route: {found:?}"
    );
}

#[test]
fn the_route_is_where_the_lists_say_it_is() {
    // If the file moves, the lists above would pass for the wrong reason: the route must still contain the calls.
    let files = product_source(&root());
    let text = |path: &str| {
        files
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, t)| t.as_str())
            .unwrap_or_else(|| panic!("{path} is not there"))
    };
    for needle in [
        "verify_logout_token",
        "AcceptedLogout",
        "end_for_logout",
        "LogoutRules",
    ] {
        assert!(text(BACKCHANNEL).contains(needle), "{needle}");
    }
    assert!(text(ROUTES).contains("ReplaySet"));
}

#[test]
fn the_scan_finds_a_call_that_is_where_it_should_not_be() {
    let files = vec![
        (
            "crates/x/src/a.rs".to_owned(),
            "let v = verify_logout_token(t);".to_owned(),
        ),
        (
            "crates/x/src/b.rs".to_owned(),
            "// verify_logout_token is only named here".to_owned(),
        ),
        (BACKCHANNEL.to_owned(), "verify_logout_token(t)".to_owned()),
        (
            "crates/core/meldframe-oidc/src/c.rs".to_owned(),
            "verify_logout_token".to_owned(),
        ),
    ];
    let found = offenders(
        &files,
        "verify_logout_token",
        &["crates/core/meldframe-oidc/"],
        &[BACKCHANNEL],
    );
    assert_eq!(found, ["crates/x/src/a.rs"]);
}
