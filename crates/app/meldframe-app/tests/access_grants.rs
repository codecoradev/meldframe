//! The Connected agents screen at the app seam (ADR-0022, slice 18): the rows in order, the three tier lines and the cap
//! a person picks (Read always in, the tiers independent), the buttons of each state, one request for each press with the
//! row busy until its answer, and what a revoke does to the approvals on screen.

#![cfg(feature = "access")]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod access_common;
mod common;

use access_common::*;
use common::Loopback;
use meldframe_app::{
    AccessAnswer, AccessOp, AccessRequest, AccessScreen, GrantAction, IdpRevoke, RevokeReason, Tier,
};
use serde_json::{Value, json};

fn ids_in_order(l: &Loopback) -> Vec<String> {
    let rows = &l.app.state().access.agents.rows;
    rows.iter().map(|r| r.id.clone()).collect()
}

fn granted(l: &Loopback, n: u8) -> Vec<(Tier, bool, bool)> {
    agent(l, n)
        .lines
        .iter()
        .map(|t| (t.tier, t.granted, t.locked))
        .collect()
}

fn revoked(n: u8, created: u64, idp: &str) -> Value {
    json!({"id": gid(n), "label": "Gone", "state": "revoked", "cap": ["read", "change"],
           "createdAt": created, "revokedAt": created + 5, "revokeReason": "revoked", "idpRevoke": idp})
}

#[test]
fn the_rows_are_pending_then_active_then_ended_and_the_newest_first_in_each() {
    let mut l = Loopback::live();
    agents_with(
        &mut l,
        vec![
            revoked(0, T + 9, "none"),
            grant(1, "active", &["read"], T + 1),
            grant(2, "pending", &["read"], T + 2),
            grant(3, "active", &["read"], T + 3),
            grant(4, "pending", &["read"], T + 4),
            revoked(5, T + 1, "none"),
        ],
    );
    let want: Vec<String> = [4, 2, 3, 1, 0, 5].iter().map(|n| gid(*n)).collect();
    assert_eq!(ids_in_order(&l), want);
    assert!(l.app.state().access.agents.loaded);
    assert!(!l.app.state().access.agents.loading);
}

#[test]
fn a_pending_row_shows_read_only_and_the_three_lines_in_the_proposed_words() {
    let mut l = Loopback::live();
    agents_with(
        &mut l,
        vec![grant(0, "pending", &["read", "change", "delete"], T)],
    );
    // what the agent asked for is the cap the row holds; what the person picks starts at Read only
    assert_eq!(
        agent(&l, 0).cap,
        vec![Tier::Read, Tier::Change, Tier::Delete]
    );
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read]);
    assert_eq!(
        granted(&l, 0),
        vec![
            (Tier::Read, true, true),
            (Tier::Change, false, false),
            (Tier::Delete, false, false)
        ]
    );
    let texts: Vec<String> = agent(&l, 0).lines.iter().map(|t| t.text.clone()).collect();
    assert_eq!(
        texts,
        vec![
            "See your designs (Read)",
            "Create and change designs; changes can be reverted (Change)",
            "Delete frames and large parts of a design; you are asked first unless you change that in Meldframe (Delete)",
        ]
    );
}

#[test]
fn the_tiers_are_independent_and_read_is_always_in() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "pending", &["read"], T)]);
    // Delete without Change is a cap the app layer allows: the tiers are a set
    pick(&mut l, 0, Tier::Delete, true);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read, Tier::Delete]);
    pick(&mut l, 0, Tier::Change, true);
    assert_eq!(
        agent(&l, 0).chosen,
        vec![Tier::Read, Tier::Change, Tier::Delete]
    );
    pick(&mut l, 0, Tier::Change, false);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read, Tier::Delete]);
    // Read cannot be switched off, and nothing changed by asking
    pick(&mut l, 0, Tier::Read, false);
    assert_eq!(refusals(&mut l), vec!["invalid"]);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read, Tier::Delete]);
    // a tier switched on twice is in once
    pick(&mut l, 0, Tier::Delete, true);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read, Tier::Delete]);
    assert_eq!(
        granted(&l, 0),
        vec![
            (Tier::Read, true, true),
            (Tier::Change, false, false),
            (Tier::Delete, true, false)
        ]
    );
}

#[test]
fn approving_sends_the_cap_the_person_picked_and_the_row_waits_with_no_buttons() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "pending", &["read", "change"], T)]);
    pick(&mut l, 0, Tier::Change, true);
    let fx = press(&mut l, 0, GrantAction::Approve);
    assert!(asks(
        &fx,
        AccessRequest::Grant {
            id: gid(0),
            action: GrantAction::Approve,
            cap: Some(vec![Tier::Read, Tier::Change])
        }
    ));
    let row = agent(&l, 0);
    assert!(row.busy && row.can.is_empty());
    // a second press while the first is out is refused and sends nothing
    assert!(press(&mut l, 0, GrantAction::Deny).is_empty());
    assert!(pick(&mut l, 0, Tier::Delete, true).is_empty());
    assert_eq!(refusals(&mut l), vec!["busy", "busy"]);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read, Tier::Change]);
}

#[test]
fn deny_and_revoke_send_no_cap() {
    let mut l = Loopback::live();
    agents_with(
        &mut l,
        vec![
            grant(0, "pending", &["read"], T),
            grant(1, "active", &["read", "change"], T),
        ],
    );
    let want = |n, action| AccessRequest::Grant {
        id: gid(n),
        action,
        cap: None,
    };
    assert!(asks(
        &press(&mut l, 0, GrantAction::Deny),
        want(0, GrantAction::Deny)
    ));
    assert!(asks(
        &press(&mut l, 1, GrantAction::Revoke),
        want(1, GrantAction::Revoke)
    ));
}

#[test]
fn the_buttons_of_each_state() {
    let mut l = Loopback::live();
    agents_with(
        &mut l,
        vec![
            grant(0, "pending", &["read"], T),
            grant(1, "active", &["read"], T),
            revoked(2, T, "confirmed"),
            revoked(3, T + 1, "failed"),
        ],
    );
    assert_eq!(
        agent(&l, 0).can,
        vec![GrantAction::Approve, GrantAction::Deny]
    );
    assert_eq!(agent(&l, 1).can, vec![GrantAction::Revoke]);
    assert_eq!(agent(&l, 2).can, vec![GrantAction::AllowAgain]);
    assert_eq!(
        agent(&l, 3).can,
        vec![GrantAction::AllowAgain, GrantAction::RetryRevoke]
    );
    assert_eq!(agent(&l, 3).revoke.map(|r| r.idp), Some(IdpRevoke::Failed));
    assert_eq!(
        agent(&l, 2).revoke.map(|r| r.reason),
        Some(RevokeReason::Revoked)
    );
}

#[test]
fn a_button_the_row_does_not_have_is_refused_and_sends_nothing() {
    let mut l = Loopback::live();
    agents_with(
        &mut l,
        vec![
            grant(0, "pending", &["read"], T),
            grant(1, "active", &["read"], T),
            revoked(2, T, "confirmed"),
        ],
    );
    for (n, action) in [
        (0, GrantAction::Revoke),
        (1, GrantAction::Approve),
        (1, GrantAction::Deny),
        (2, GrantAction::Revoke),
        (2, GrantAction::RetryRevoke),
    ] {
        assert!(press(&mut l, n, action).is_empty(), "{n} {action:?}");
    }
    assert_eq!(refusals(&mut l), vec!["not_allowed"; 5]);
}

#[test]
fn an_id_that_is_not_a_grant_id_or_not_on_screen_is_refused_before_anything_is_sent() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    for id in [
        "",
        "gr_short",
        "apr_00000000000000000000000000000000",
        "gr_AAAAAAAAAAAAAAAAAAAA",
        "../x",
    ] {
        let fx = op(
            &mut l,
            AccessOp::Grant {
                id: id.into(),
                action: GrantAction::Revoke,
            },
        );
        assert!(fx.is_empty(), "{id}");
    }
    assert_eq!(refusals(&mut l), vec!["invalid_id"; 5]);
    // well formed, but not a row of this screen
    assert!(press(&mut l, 9, GrantAction::Revoke).is_empty());
    assert_eq!(refusals(&mut l), vec!["not_found"]);
}

#[test]
fn the_cap_of_an_active_grant_cannot_be_picked_and_its_lines_are_locked() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read", "change"], T)]);
    assert!(pick(&mut l, 0, Tier::Delete, true).is_empty());
    assert_eq!(refusals(&mut l), vec!["not_allowed"]);
    assert_eq!(
        granted(&l, 0),
        vec![
            (Tier::Read, true, true),
            (Tier::Change, true, true),
            (Tier::Delete, false, true)
        ]
    );
}

#[test]
fn allow_again_sends_the_cap_picked_for_the_ended_grant_which_starts_at_read_only() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![revoked(0, T, "confirmed")]);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read]);
    pick(&mut l, 0, Tier::Change, true);
    let fx = press(&mut l, 0, GrantAction::AllowAgain);
    assert!(asks(
        &fx,
        AccessRequest::Grant {
            id: gid(0),
            action: GrantAction::AllowAgain,
            cap: Some(vec![Tier::Read, Tier::Change])
        }
    ));
}

#[test]
fn what_a_person_picked_stays_when_the_list_is_read_again() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "pending", &["read", "change"], T)]);
    pick(&mut l, 0, Tier::Change, true);
    grants_answer(&mut l, vec![grant(0, "pending", &["read", "change"], T)]);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read, Tier::Change]);
    // the grant became active (another tab approved it): the cap it holds is what shows, and the pick is gone
    grants_answer(&mut l, vec![grant(0, "active", &["read"], T)]);
    assert_eq!(agent(&l, 0).chosen, vec![Tier::Read]);
    assert_eq!(granted(&l, 0)[1], (Tier::Change, false, true));
}

#[test]
fn a_decision_that_is_out_stays_marked_when_the_list_is_read_again_and_ends_with_its_answer() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    press(&mut l, 0, GrantAction::Revoke);
    grants_answer(&mut l, vec![grant(0, "active", &["read"], T)]);
    assert!(agent(&l, 0).busy && agent(&l, 0).can.is_empty());
    let fx = wire(
        &mut l,
        AccessAnswer::Grant {
            id: gid(0),
            action: GrantAction::Revoke,
            status: 200,
            body: "{}".into(),
        },
    );
    assert!(!agent(&l, 0).busy);
    // the list is read again to show what the server made of it
    assert!(asks(&fx, AccessRequest::FetchGrants {}));
}

#[test]
fn a_refused_decision_frees_the_row_and_says_the_code_and_a_stale_one_reads_the_list_again() {
    let mut l = Loopback::live();
    agents_with(
        &mut l,
        vec![
            grant(0, "pending", &["read"], T),
            grant(1, "active", &["read"], T),
        ],
    );
    press(&mut l, 0, GrantAction::Approve);
    let fx = wire(
        &mut l,
        AccessAnswer::Grant {
            id: gid(0),
            action: GrantAction::Approve,
            status: 403,
            body: r#"{"error":{"code":"forbidden"}}"#.into(),
        },
    );
    assert_eq!(refusals(&mut l), vec!["forbidden"]);
    assert!(!agent(&l, 0).busy);
    assert_eq!(
        agent(&l, 0).can,
        vec![GrantAction::Approve, GrantAction::Deny]
    );
    assert!(requests(&fx).is_empty());
    press(&mut l, 1, GrantAction::Revoke);
    let fx = wire(
        &mut l,
        AccessAnswer::Grant {
            id: gid(1),
            action: GrantAction::Revoke,
            status: 409,
            body: r#"{"error":{"code":"conflict"}}"#.into(),
        },
    );
    assert_eq!(refusals(&mut l), vec!["conflict"]);
    assert!(asks(&fx, AccessRequest::FetchGrants {}));
}

#[test]
fn a_revoke_reads_the_approvals_again_because_the_server_denies_those_of_the_grant() {
    let mut l = Loopback::live();
    agents_with(
        &mut l,
        vec![grant(0, "active", &["read", "change", "delete"], T)],
    );
    open_screen(&mut l, AccessScreen::Approvals);
    approvals_answer(&mut l, T, vec![approval(1, T, T + 15 * MIN)]);
    assert_eq!(approval_ids(&l), vec![aid(1)]);
    press(&mut l, 0, GrantAction::Revoke);
    let fx = wire(
        &mut l,
        AccessAnswer::Grant {
            id: gid(0),
            action: GrantAction::Revoke,
            status: 200,
            body: "{}".into(),
        },
    );
    assert!(asks(&fx, AccessRequest::FetchGrants {}));
    assert!(asks(&fx, AccessRequest::FetchApprovals {}));
    // the answer has none left: the panel is empty
    approvals_answer(&mut l, T + 1, vec![]);
    assert!(approval_ids(&l).is_empty());
    // other buttons do not read the approvals
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "pending", &["read"], T)]);
    open_screen(&mut l, AccessScreen::Approvals);
    approvals_answer(&mut l, T, vec![]);
    press(&mut l, 0, GrantAction::Deny);
    let fx = wire(
        &mut l,
        AccessAnswer::Grant {
            id: gid(0),
            action: GrantAction::Deny,
            status: 200,
            body: "{}".into(),
        },
    );
    assert!(!asks(&fx, AccessRequest::FetchApprovals {}));
}
