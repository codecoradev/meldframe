//! Rule U9 for the access screens (ADR-0022, slice 18): every text the server sends (the names of a person and a
//! workspace, the label of a client, the actor, file, kind and node of an approval, the code of a refusal) is made safe and
//! capped once, where the answer enters the app layer, so what a front end draws holds no hidden or control character, no
//! direction mark and nothing longer than its cap; ids and codes of the wrong shape are not kept at all.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod access_common;
mod common;

use access_common::*;
use common::{CASES, Loopback};
use meldframe_app::{AccessAnswer, AccessOp, AccessScreen, ApprovalDecision, SessionState};
use meldframe_text::is_hidden_text;
use serde_json::{Value, json};

/// The strings of a JSON value, keys included.
fn texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
        Value::Object(m) => m.iter().for_each(|(k, x)| {
            out.push(k.clone());
            texts(x, out);
        }),
        _ => {}
    }
}

/// No character a person cannot see is left anywhere in what the screens hold.
fn clean(l: &Loopback, what: &str) {
    let mut all = Vec::new();
    texts(&state(l), &mut all);
    for t in all {
        assert!(
            !t.chars().any(is_hidden_text),
            "{what}: {t:?} holds a hidden character"
        );
    }
}

fn hostile_session(name: &str, workspace: &str) -> String {
    json!({"person": {"id": PERSON, "name": name}, "workspace": {"id": WORKSPACE, "name": workspace}}).to_string()
}

#[test]
fn the_names_of_the_person_and_the_workspace_are_made_safe_for_each_hostile_case() {
    for case in &CASES {
        let mut l = Loopback::live();
        wire(
            &mut l,
            AccessAnswer::Session {
                status: 200,
                body: hostile_session(case.given, case.given),
            },
        );
        let SessionState::SignedIn {
            name,
            workspace_name,
            ..
        } = l.app.state().access.session.clone()
        else {
            panic!("{}: signed in", case.what)
        };
        assert_eq!(name, case.name, "{}", case.what);
        assert_eq!(workspace_name, case.name, "{}", case.what);
        clean(&l, case.what);
    }
}

#[test]
fn a_name_that_cleans_to_nothing_shows_the_id_and_a_long_one_is_cut() {
    let mut l = Loopback::live();
    wire(
        &mut l,
        AccessAnswer::Session {
            status: 200,
            body: hostile_session("\u{202e}\u{200b}\u{2800}", &"w".repeat(10_000)),
        },
    );
    let SessionState::SignedIn {
        name,
        workspace_name,
        ..
    } = l.app.state().access.session.clone()
    else {
        panic!("signed in")
    };
    assert_eq!(name, PERSON);
    assert!(workspace_name.chars().count() <= meldframe_text::MAX_ACTOR);
    assert!(!workspace_name.is_empty());
}

#[test]
fn the_label_of_a_client_is_made_safe_for_each_hostile_case_cut_and_falls_back_to_the_id() {
    for case in &CASES {
        let mut l = Loopback::live();
        let mut g = grant(0, "pending", &["read"], T);
        g["label"] = json!(case.given);
        agents_with(&mut l, vec![g]);
        assert_eq!(agent(&l, 0).label, case.name, "{}", case.what);
        clean(&l, case.what);
    }
    let mut l = Loopback::live();
    let mut empty = grant(0, "pending", &["read"], T);
    empty["label"] = json!("\u{202e}\u{200b}");
    let mut long = grant(1, "pending", &["read"], T + 1);
    long["label"] = json!("é".repeat(100_000));
    agents_with(&mut l, vec![empty, long]);
    assert_eq!(agent(&l, 0).label, gid(0));
    let cut = agent(&l, 1).label;
    assert!(cut.chars().count() <= 128 && !cut.is_empty());
    clean(&l, "label");
}

#[test]
fn the_text_of_an_approval_is_an_identifier_made_safe_and_a_row_with_nothing_left_is_not_shown() {
    for case in &CASES {
        let mut l = Loopback::live();
        let mut row = approval(1, T, T + 15 * MIN);
        row["file"] = json!(case.given);
        row["kind"] = json!(case.given);
        row["nodeId"] = json!(case.given);
        row["actor"] = json!(format!("agent:{}", case.given));
        approvals_with(&mut l, vec![row]);
        let rows = &l.app.state().access.approvals.rows;
        assert_eq!(rows.len(), 1, "{}", case.what);
        // an identifier is made safe, and its white space is left as the server sent it
        let want = meldframe_text::identifier(case.given, 128, 128);
        assert_eq!(rows[0].file, want, "{}", case.what);
        assert_eq!(rows[0].node_id, want, "{}", case.what);
        clean(&l, case.what);
    }
    for field in ["actor", "file", "kind", "nodeId"] {
        let mut l = Loopback::live();
        let mut hidden = approval(1, T, T + 15 * MIN);
        hidden[field] = json!("\u{202e}\u{200b}\u{7}");
        approvals_with(&mut l, vec![hidden, approval(2, T + 1, T + 15 * MIN)]);
        assert_eq!(approval_ids(&l), vec![aid(2)], "{field}");
    }
    let mut l = Loopback::live();
    let mut long = approval(1, T, T + 15 * MIN);
    long["file"] = json!("f".repeat(50_000));
    long["kind"] = json!("k".repeat(50_000));
    long["nodeId"] = json!("n".repeat(50_000));
    long["actor"] = json!(format!("agent:{}", "a".repeat(50_000)));
    approvals_with(&mut l, vec![long]);
    let r = &l.app.state().access.approvals.rows[0];
    assert!(r.file.len() <= 128 && r.kind.len() <= 64 && r.node_id.len() <= 128);
    assert!(r.actor.actor.chars().count() <= 128);
}

#[test]
fn a_code_with_hidden_characters_or_the_wrong_shape_is_not_kept() {
    for code in [
        "for\u{202e}bidden",
        "for\u{200b}bidden",
        "Forbidden",
        "9lives",
        "has space",
        "<b>x</b>",
        &"a".repeat(65),
        "",
    ] {
        let mut l = Loopback::live();
        agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
        op(
            &mut l,
            AccessOp::Show {
                screen: AccessScreen::Agents,
            },
        );
        wire(
            &mut l,
            AccessAnswer::Grants {
                status: 500,
                body: json!({"error": {"code": code}}).to_string(),
            },
        );
        assert_eq!(
            l.app.state().access.agents.error.as_deref(),
            Some("unavailable"),
            "{code:?}"
        );
        clean(&l, code);
    }
}

#[test]
fn an_id_with_a_hidden_or_wrong_character_is_not_an_id_in_an_answer_or_an_action() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![]);
    let bad = [
        format!("gr_{}\u{200b}", "a".repeat(19)),
        format!("gr_{}\u{202e}", "a".repeat(19)),
        format!("gr_{}A", "a".repeat(19)),
        format!("gr_{}1", "a".repeat(19)),
        format!("gr_{}", "a".repeat(21)),
    ];
    for id in &bad {
        let mut g = grant(0, "active", &["read"], T);
        g["id"] = json!(id);
        wire(
            &mut l,
            AccessAnswer::Grants {
                status: 200,
                body: json!({"grants": [g]}).to_string(),
            },
        );
        assert!(l.app.state().access.agents.rows.is_empty(), "{id:?}");
        assert_eq!(
            l.app.state().access.agents.error.as_deref(),
            Some("unavailable")
        );
        let fx = op(
            &mut l,
            AccessOp::Grant {
                id: id.clone(),
                action: meldframe_app::GrantAction::Revoke,
            },
        );
        assert!(fx.is_empty());
    }
    let mut a = Loopback::live();
    sign_in(&mut a);
    open_screen(&mut a, AccessScreen::Approvals);
    let mut row = approval(1, T, T + 15 * MIN);
    row["id"] = json!(format!("apr_{}\u{200b}", "0".repeat(31)));
    approvals_answer(&mut a, T, vec![row]);
    assert!(a.app.state().access.approvals.rows.is_empty());
    assert!(
        decide(&mut a, 1, ApprovalDecision::Deny).is_empty(),
        "nothing to answer"
    );
}

#[test]
fn a_body_of_a_proxy_a_deep_one_and_a_huge_one_are_failed_reads_that_change_nothing() {
    let deep = format!("{}{}", "[".repeat(5_000), "]".repeat(5_000));
    let huge = format!(r#"{{"grants":[],"pad":"{}"}}"#, "x".repeat(2_000_000));
    for body in [
        "<html><body>502</body></html>".to_string(),
        "\u{feff}{\"grants\":[]}".to_string(),
        deep,
        huge,
        "null".into(),
        "{\"grants\":null}".into(),
        "{\"grants\":{}}".into(),
    ] {
        let mut l = Loopback::live();
        agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
        op(&mut l, AccessOp::Retry {});
        wire(
            &mut l,
            AccessAnswer::Grants {
                status: 200,
                body: body.clone(),
            },
        );
        let s = &l.app.state().access.agents;
        // a huge body with only a pad field is still a valid list: unknown fields are ignored
        if body.contains("\"pad\"") {
            assert!(s.rows.is_empty() && s.error.is_none());
        } else {
            assert_eq!(s.rows.len(), 1, "{}", &body[..body.len().min(40)]);
            assert_eq!(s.error.as_deref(), Some("unavailable"));
        }
    }
}
