//! Reading the list of grants at the app seam (ADR-0022, slice 18): a read is not asked twice while it is out, a failed read
//! keeps the rows and says its code, the forms the server writes (a bare list, a cap as text, a word nobody here knows) read
//! alike, and a body that is not the server's is a failed read that changes nothing.

#![cfg(feature = "access")]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod access_common;
mod common;

use access_common::*;
use common::Loopback;
use meldframe_app::{AccessAnswer, AccessOp, AccessRequest, AccessScreen, GrantStatus, Tier};
use serde_json::{Value, json};

fn ids_in_order(l: &Loopback) -> Vec<String> {
    let rows = &l.app.state().access.agents.rows;
    rows.iter().map(|r| r.id.clone()).collect()
}

#[test]
fn a_read_that_is_out_is_not_asked_twice() {
    let mut l = Loopback::live();
    sign_in(&mut l);
    assert!(asks(
        &open_screen(&mut l, AccessScreen::Agents),
        AccessRequest::FetchGrants {}
    ));
    assert!(open_screen(&mut l, AccessScreen::Agents).is_empty());
    assert!(op(&mut l, AccessOp::Retry {}).is_empty());
    grants_answer(&mut l, vec![]);
    assert!(asks(
        &op(&mut l, AccessOp::Retry {}),
        AccessRequest::FetchGrants {}
    ));
}

#[test]
fn a_failed_read_keeps_the_rows_and_says_the_code_and_retry_reads_again() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    for (status, body, code) in [
        (500, r#"{"error":{"code":"internal"}}"#, "internal"),
        (502, "<html>bad gateway</html>", "unavailable"),
        (200, "<html>not the server</html>", "unavailable"),
        (
            200,
            r#"{"grants":[{"id":"gr_short","state":"active","cap":[],"createdAt":1}]}"#,
            "unavailable",
        ),
        // the server writes a cap as a list: a text is not its answer
        (
            200,
            r#"{"grants":[{"id":"gr_aaaaaaaaaaaaaaaaaaaa","state":"active","cap":"read","createdAt":1}]}"#,
            "unavailable",
        ),
        // the names of an older guess are not the server's: no `createdAt` is a failed read
        (
            200,
            r#"{"grants":[{"id":"gr_aaaaaaaaaaaaaaaaaaaa","state":"active","tierCap":["read"],"createdAtMs":1}]}"#,
            "unavailable",
        ),
    ] {
        op(&mut l, AccessOp::Retry {});
        wire(
            &mut l,
            AccessAnswer::Grants {
                status,
                body: body.into(),
            },
        );
        let s = &l.app.state().access.agents;
        assert_eq!(s.error.as_deref(), Some(code), "{body}");
        assert_eq!(s.rows.len(), 1, "{body}");
        assert!(!s.loading);
    }
    op(&mut l, AccessOp::Retry {});
    grants_answer(&mut l, vec![grant(0, "active", &["read"], T)]);
    assert_eq!(l.app.state().access.agents.error, None);
}

#[test]
fn the_wire_forms_of_the_server_read_alike_a_bare_list_and_unknown_words() {
    let mut l = Loopback::live();
    sign_in(&mut l);
    open_screen(&mut l, AccessScreen::Agents);
    let body = json!([
        {"id": gid(0), "state": "active", "cap": ["read", "change"], "createdAt": T, "extra": 1},
        {"id": gid(1), "state": "snoozed", "cap": ["read"], "createdAt": T},
        {"id": gid(2), "state": "pending", "cap": ["superuser"], "createdAt": T},
        {"id": gid(3), "state": "pending", "cap": [], "createdAt": T + 1},
        {"id": gid(3), "state": "active", "cap": ["read"], "createdAt": T + 2},
    ]);
    wire(
        &mut l,
        AccessAnswer::Grants {
            status: 200,
            body: body.to_string(),
        },
    );
    // the unknown state is left out, and a repeated id is shown once
    assert_eq!(ids_in_order(&l), vec![gid(3), gid(2), gid(0)]);
    assert_eq!(agent(&l, 0).cap, vec![Tier::Read, Tier::Change]);
    // a word that is not a tier, and no tier at all, read as Read only
    assert_eq!(agent(&l, 2).cap, vec![Tier::Read]);
    assert_eq!(agent(&l, 3).status, GrantStatus::Pending);
    assert_eq!(agent(&l, 3).cap, vec![Tier::Read]);
    // the label falls back to the id
    assert_eq!(agent(&l, 0).label, gid(0));
}

#[test]
fn a_body_with_a_time_past_two_to_the_53_or_too_many_rows_is_a_failed_read() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![]);
    let huge = json!({"grants": [{"id": gid(0), "state": "active", "cap": ["read"], "createdAt": 9_007_199_254_740_992u64}]});
    wire(
        &mut l,
        AccessAnswer::Grants {
            status: 200,
            body: huge.to_string(),
        },
    );
    assert_eq!(
        l.app.state().access.agents.error.as_deref(),
        Some("unavailable")
    );
    let id = |n: u8| {
        format!(
            "gr_{}{}{}",
            "a".repeat(18),
            char::from(b'a' + n / 26),
            char::from(b'a' + n % 26)
        )
    };
    let many: Vec<Value> = (0..201u8)
        .map(|n| json!({"id": id(n), "state": "active", "cap": ["read"], "createdAt": n}))
        .collect();
    op(&mut l, AccessOp::Retry {});
    wire(
        &mut l,
        AccessAnswer::Grants {
            status: 200,
            body: json!({"grants": many}).to_string(),
        },
    );
    assert_eq!(
        l.app.state().access.agents.error.as_deref(),
        Some("unavailable")
    );
    assert!(l.app.state().access.agents.rows.is_empty());
}

#[test]
fn closing_the_screen_leaves_the_rows_and_stops_asking() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    op(&mut l, AccessOp::Tick { now_ms: T });
    op(
        &mut l,
        AccessOp::Hide {
            screen: AccessScreen::Agents,
        },
    );
    assert!(!l.app.state().access.agents.open);
    assert!(
        op(
            &mut l,
            AccessOp::Tick {
                now_ms: T + 60 * MIN
            }
        )
        .is_empty()
    );
}
