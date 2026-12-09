//! The states that have a golden, built once for the goldens and the glossary scan.

use super::*;
use meldframe_app::{AccessScreen, ApprovalDecision, GrantAction};
use meldframe_ui_rune::bound::Theme;

fn rows() -> Vec<serde_json::Value> {
    vec![
        grant(1, "Claude", "pending", &["read"], T),
        grant(2, "Helper", "active", &["read", "change"], T - MIN),
        ended(
            grant(3, "Zed", "revoked", &["read"], T - 2 * MIN),
            "revoked",
            "failed",
            T - MIN,
        ),
    ]
}

fn approvals() -> Vec<serde_json::Value> {
    vec![
        approval(1, "agent:claude", "file_dev", T - 2 * MIN, T + 10 * MIN),
        approval(2, "agent:helper", "file_dev", T - MIN, T + 5 * MIN),
    ]
}

pub fn states(theme: Theme) -> Vec<(&'static str, Rt)> {
    let mut out = Vec::new();

    let mut rt = window(theme);
    sign_in(&mut rt);
    rest(&mut rt);
    out.push(("bar", rt));

    let mut rt = window(theme);
    agents_with(&mut rt, rows());
    rest(&mut rt);
    out.push(("agents", rt));

    let mut rt = window(theme);
    agents_with(&mut rt, rows());
    press(&mut rt, &keys_grant("approve", 1));
    rest(&mut rt);
    out.push(("agents-busy", rt));

    let mut rt = window(theme);
    agents_with(&mut rt, rows());
    press(&mut rt, &keys_grant("deny", 1));
    grant_done(
        &mut rt,
        1,
        GrantAction::Deny,
        409,
        Some("grant_wrong_state"),
    );
    rest(&mut rt);
    out.push(("agents-refused", rt));

    let mut rt = window(theme);
    agents_with(&mut rt, Vec::new());
    rest(&mut rt);
    out.push(("agents-empty", rt));

    let mut rt = window(theme);
    sign_in(&mut rt);
    show(&mut rt, AccessScreen::Agents);
    answer(
        &mut rt,
        meldframe_app::AccessAnswer::Grants {
            status: 503,
            body: "{}".into(),
        },
    );
    rest(&mut rt);
    out.push(("agents-failed", rt));

    let mut rt = window(theme);
    approvals_with(&mut rt, approvals());
    rest(&mut rt);
    out.push(("approvals", rt));

    let mut rt = window(theme);
    approvals_with(&mut rt, approvals());
    press(&mut rt, &access_ui_rune::keys::approval("approve", &aid(1)));
    approval_done(
        &mut rt,
        1,
        ApprovalDecision::Approve,
        409,
        Some("approval_not_pending"),
    );
    rest(&mut rt);
    out.push(("approvals-refused", rt));

    let mut rt = window(theme);
    approvals_with(&mut rt, Vec::new());
    rest(&mut rt);
    out.push(("approvals-empty", rt));

    out
}

fn keys_grant(kind: &str, n: u8) -> String {
    access_ui_rune::keys::grant(kind, &gid(n))
}
