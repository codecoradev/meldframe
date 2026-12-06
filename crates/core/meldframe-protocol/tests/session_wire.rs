//! `GET /v1/session` tells the page who is signed in: the workspace, the actor and the risk tiers the session may
//! reach. It carries no token, no cookie, no e-mail address and no time.

use meldframe_protocol::SessionInfo;

#[test]
fn a_session_has_the_documented_wire_shape() {
    let info = SessionInfo {
        workspace: "ws_1".into(),
        actor: "person:p_1".into(),
        tiers: vec!["read".into(), "change".into(), "delete".into()],
    };
    assert_eq!(
        serde_json::to_string(&info).unwrap(),
        r#"{"workspace":"ws_1","actor":"person:p_1","tiers":["read","change","delete"]}"#
    );
    let back: SessionInfo = serde_json::from_str(
        r#"{"workspace":"ws_1","actor":"person:p_1","tiers":["read","change","delete"]}"#,
    )
    .unwrap();
    assert_eq!(back, info);
}

#[test]
fn an_unknown_field_or_a_missing_one_is_refused() {
    for bad in [
        r#"{"workspace":"w","actor":"a","tiers":[],"email":"x@y.example"}"#,
        r#"{"workspace":"w","actor":"a"}"#,
        r#"{"actor":"a","tiers":[]}"#,
    ] {
        assert!(serde_json::from_str::<SessionInfo>(bad).is_err(), "{bad}");
    }
}
