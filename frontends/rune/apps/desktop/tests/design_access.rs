//! The access screens in the editor root (ADR-0022 slice 19b, Rune web), through Rune's headless runtime and the real app layer: the bar of Approvals, Connected
//! agents and Sign out is drawn for a person who is signed in and for nobody else, it sits over the canvas clear of the cards, the tool bar
//! and the corner, a press asks the app layer, which asks the transport (the effects the shell kept in its outbox), the two screens
//! open over the page, say a refusal in their words, stop the plain keys from reaching the canvas, close with Escape and give the focus
//! back. The crate's own rules are `access-ui-rune`'s tests, and the requests' paths and bodies are `meldframe-net-core`'s. Headless on
//! Linux: no browser, no server, no sign-in provider (the answers are made up).

use meldframe_app::{AccessAnswer, AccessRequest, Action, Effect, GrantAction, Tier};
use rune::Key;
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::design::*;

const T: u64 = 1_700_000_000_000;
const GRANT: &str = "gr_aaaaaaaaaaaaaaaaaaaa";

fn answer(rt: &mut Rt, answer: AccessAnswer) {
    act(
        rt,
        vec![Action::Wire {
            wire: meldframe_app::Wire::Access { answer },
        }],
    );
}

fn sign_in(rt: &mut Rt, actor: &str) {
    answer(
        rt,
        AccessAnswer::Session {
            now_ms: 0,
            status: 200,
            body: json!({"workspace": "ws_aaaaaaaaaaaaaaaaaaaa", "actor": actor, "tiers": ["read", "change", "delete"]})
                .to_string(),
        },
    );
}

fn requests(rt: &Rt) -> Vec<AccessRequest> {
    rt.state
        .outbox()
        .iter()
        .filter_map(|e| match e {
            Effect::Access { request } => Some(request.clone()),
            _ => None,
        })
        .collect()
}

fn pending_grant() -> serde_json::Value {
    json!({"id": GRANT, "actor": format!("agent:{GRANT}"), "label": "Claude", "state": "pending", "cap": ["read"],
           "createdAt": T, "lastUsedAt": null, "revokedAt": null, "revokeReason": null, "idpRevoke": "none",
           "confirmedAt": null, "idpAttempts": 0, "idpNextAttemptAt": null})
}

fn grants(rt: &mut Rt) {
    answer(
        rt,
        AccessAnswer::Grants {
            status: 200,
            body: json!({"grants": [pending_grant()], "total": 1}).to_string(),
        },
    );
}

fn person() -> Rt {
    let mut rt = window(&["r1"]);
    sign_in(&mut rt, "person:per_aaaaaaaaaaaaaaaaaaaa");
    rt
}

#[test]
fn nobody_gets_the_bar_until_the_server_says_a_person_is_signed_in() {
    let mut rt = window(&["r1"]);
    assert!(element(&rt, "access-bar").is_none(), "nobody is known");
    sign_in(&mut rt, "agent:dev");
    assert!(
        element(&rt, "access-bar").is_none(),
        "a development token is an agent: no bar"
    );
    sign_in(&mut rt, "person:per_aaaaaaaaaaaaaaaaaaaa");
    assert!(element(&rt, "access-bar").is_some());
    answer(
        &mut rt,
        AccessAnswer::Session {
            now_ms: 0,
            status: 401,
            body: json!({"error": {"code": "unauthenticated", "message": "x", "retryable": false}})
                .to_string(),
        },
    );
    assert!(
        element(&rt, "access-bar").is_none(),
        "a 401 signs the person out"
    );
}

#[test]
fn the_bar_is_over_the_canvas_clear_of_the_cards_the_tool_bar_and_the_corner() {
    let mut rt = person();
    let _ = &mut rt;
    for (size, name) in [((1280.0, 800.0), "1280x800"), ((1440.0, 900.0), "1440x900")] {
        let mut rt = meldframe_desktop::headless::runtime_of(
            meldframe_desktop::editor::Root::Editor,
            size,
            || {
                let mut s = state(vec!["r1".into()]);
                s.act(Action::Wire {
                    wire: meldframe_app::Wire::Access {
                        answer: AccessAnswer::Session {
                            now_ms: 0,
                            status: 200,
                            body: json!({"workspace": "ws_aaaaaaaaaaaaaaaaaaaa", "actor": "person:per_aaaaaaaaaaaaaaaaaaaa", "tiers": ["read"]})
                                .to_string(),
                        },
                    },
                });
                s
            },
        );
        settle(&mut rt);
        let bar = must(&rt, "access-bar");
        for other in ["left-card", "right-card", "corner", "toolbar"] {
            if let Some(o) = element(&rt, other) {
                let apart = bar.rect[0] + bar.rect[2] <= o.rect[0]
                    || o.rect[0] + o.rect[2] <= bar.rect[0]
                    || bar.rect[1] + bar.rect[3] <= o.rect[1]
                    || o.rect[1] + o.rect[3] <= bar.rect[1];
                assert!(
                    apart,
                    "{name}: the bar {:?} overlaps {other} {:?}",
                    bar.rect, o.rect
                );
            }
        }
        for key in ["open-approvals", "open-agents", "sign-out"] {
            let b = must(&rt, key);
            assert!(
                b.rect[2] >= 24.0 && b.rect[3] >= 24.0,
                "{name}: {key} is a target of 24 points or more"
            );
        }
    }
}

#[test]
fn a_press_on_a_button_asks_the_app_which_asks_the_transport() {
    let mut rt = person();
    click(&mut rt, "open-agents");
    assert_eq!(requests(&rt).last(), Some(&AccessRequest::FetchGrants {}));
    assert!(element(&rt, "agents-dialog").is_some());
    grants(&mut rt);
    click(&mut rt, &format!("approve-{GRANT}"));
    assert_eq!(
        requests(&rt).last(),
        Some(&AccessRequest::Grant {
            id: GRANT.into(),
            action: GrantAction::Approve,
            cap: Some(vec![Tier::Read]),
        })
    );
}

#[test]
fn sign_out_asks_to_end_this_sign_in_only() {
    let mut rt = person();
    click(&mut rt, "sign-out");
    assert_eq!(
        requests(&rt).last(),
        Some(&AccessRequest::SignOut { all: false })
    );
}

#[test]
fn a_refusal_is_said_in_the_screens_words_and_the_line_goes_with_the_screen() {
    let mut rt = person();
    click(&mut rt, "open-agents");
    grants(&mut rt);
    click(&mut rt, &format!("deny-{GRANT}"));
    answer(
        &mut rt,
        AccessAnswer::Grant {
            id: GRANT.into(),
            action: GrantAction::Deny,
            status: 409,
            body:
                json!({"error": {"code": "grant_wrong_state", "message": "x", "retryable": false}})
                    .to_string(),
        },
    );
    let said = element(&rt, "access-message-text")
        .and_then(|e| e.text)
        .unwrap_or_default();
    assert!(said.contains("Nothing was changed"), "{said:?}");
    assert!(!said.contains("grant_wrong_state"));
    press(&mut rt, Key::Escape);
    click(&mut rt, "open-agents");
    assert!(
        !element(&rt, "access-message-text")
            .and_then(|e| e.text)
            .unwrap_or_default()
            .contains("Nothing was changed"),
        "the line does not come back with the screen"
    );
}

#[test]
fn the_plain_keys_do_nothing_to_the_canvas_while_a_screen_is_open_and_escape_gives_the_focus_back()
{
    let mut rt = person();
    click(&mut rt, "open-approvals");
    answer(
        &mut rt,
        AccessAnswer::Approvals {
            now_ms: T,
            status: 200,
            body: json!({"approvals": [], "total": 0}).to_string(),
        },
    );
    let before = rt.state.app().state().selection.clone();
    assert_eq!(before, ["r1"]);
    let ops = rt.state.outbox().len();
    press(&mut rt, Key::Delete);
    assert_eq!(
        rt.state.app().state().selection,
        before,
        "Delete reaches nothing behind the screen"
    );
    assert_eq!(
        rt.state.outbox().len(),
        ops,
        "and asks nothing of the server"
    );
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "approvals-dialog").is_none());
    assert_eq!(focused(&rt).as_deref(), Some("open-approvals"));
}

#[test]
fn a_refusal_the_open_screen_says_in_its_own_line_is_not_a_toast_as_well() {
    let mut rt = person();
    click(&mut rt, "open-agents");
    grants(&mut rt);
    click(&mut rt, &format!("approve-{GRANT}"));
    answer(
        &mut rt,
        AccessAnswer::Grant {
            id: GRANT.into(),
            action: GrantAction::Approve,
            status: 404,
            body: json!({"error": {"code": "grant_not_found", "message": "x", "retryable": false}})
                .to_string(),
        },
    );
    let line = element(&rt, "access-message-text").and_then(|e| e.text);
    assert!(
        line.as_deref()
            .is_some_and(|t| t.contains("no longer listed")),
        "the screen says it: {line:?}"
    );
    assert_eq!(
        rt.state.toast_text(),
        None,
        "and the toast does not say it again, in words about a node"
    );
}

#[test]
fn a_refusal_with_no_screen_open_is_still_a_toast() {
    let mut rt = person();
    assert!(element(&rt, "agents-dialog").is_none());
    act(
        &mut rt,
        vec![Action::Access {
            op: meldframe_app::AccessOp::Grant {
                id: "not-an-id".into(),
                action: GrantAction::Deny,
            },
        }],
    );
    assert!(
        rt.state.toast_text().is_some(),
        "no screen is there to say it, so the toast does"
    );
}
