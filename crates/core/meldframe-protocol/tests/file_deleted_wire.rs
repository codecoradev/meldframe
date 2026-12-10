//! The file-deleted frame is an ephemeral frame of a live stream: the room that was removed, and nothing else.

use meldframe_protocol::ServerMsg;

#[test]
fn a_file_deleted_frame_has_the_documented_wire_shape() {
    let m = ServerMsg::FileDeleted {
        room: "file_a".into(),
    };
    assert_eq!(
        serde_json::to_string(&m).unwrap(),
        r#"{"type":"fileDeleted","room":"file_a"}"#
    );
    let back: ServerMsg =
        serde_json::from_str(r#"{"type":"fileDeleted","room":"file_a"}"#).unwrap();
    assert!(matches!(back, ServerMsg::FileDeleted { room } if room == "file_a"));
    assert!(serde_json::from_str::<ServerMsg>(r#"{"type":"fileDeleted"}"#).is_err());
    assert!(
        serde_json::from_str::<ServerMsg>(r#"{"type":"fileDeleted","room":"a","x":1}"#).is_err()
    );
}
