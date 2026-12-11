//! A build without the `access` feature (what a build that draws no access screen links; the Rune build has the feature on through `access-ui-rune`): every
//! access action is dropped with no effect and no event, a raw answer of the access routes does the same, and the state
//! stays what it was made as. Run with `cargo test -p meldframe-app --no-default-features`; with the feature on, the
//! other `access_*.rs` files hold the behaviour.

#![cfg(not(feature = "access"))]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::Loopback;
use meldframe_app::{
    AccessAnswer, AccessOp, AccessScreen, Action, ApprovalDecision, GrantAction, SessionState, Wire,
};

#[test]
fn every_access_action_is_dropped_and_the_state_stays_unknown_and_empty() {
    let mut l = Loopback::live();
    let before = serde_json::to_value(&l.app.state().access).unwrap();
    let id = "gr_aaaaaaaaaaaaaaaaaaaa".to_string();
    for op in [
        AccessOp::CheckSession {},
        AccessOp::SignIn {},
        AccessOp::SignOut { all: true },
        AccessOp::Show {
            screen: AccessScreen::Agents,
        },
        AccessOp::Retry {},
        AccessOp::Grant {
            id: id.clone(),
            action: GrantAction::Revoke,
        },
        AccessOp::Decide {
            id: "apr_00000000000000000000000000000001".into(),
            decision: ApprovalDecision::Approve,
        },
        AccessOp::Tick { now_ms: 5 },
    ] {
        let fx = l.send(Action::Access { op });
        assert!(
            fx.iter()
                .all(|e| !matches!(e, meldframe_app::Effect::Access { .. })),
            "{fx:?}"
        );
    }
    assert_eq!(l.app.state().access.session, SessionState::Unknown {});
    assert_eq!(serde_json::to_value(&l.app.state().access).unwrap(), before);
}

#[test]
fn a_raw_answer_of_an_access_route_is_dropped_too() {
    let mut l = Loopback::live();
    let before = serde_json::to_value(&l.app.state().access).unwrap();
    let fx = l.send(Action::Wire {
        wire: Wire::Access {
            answer: AccessAnswer::Session {
                status: 200,
                body: r#"{"workspace":"ws_aaaaaaaaaaaaaaaaaaaa","actor":"person:per_aaaaaaaaaaaaaaaaaaaa","tiers":[]}"#
                    .into(),
            now_ms: 0,
        }
        }
    });
    assert!(fx.is_empty(), "{fx:?}");
    assert_eq!(serde_json::to_value(&l.app.state().access).unwrap(), before);
}
