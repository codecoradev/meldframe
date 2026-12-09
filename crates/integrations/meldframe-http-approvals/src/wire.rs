//! What the routes read and write: the id in a path, the body of an answer, and an approval as the screen shows it.
//!
//! An approval is shown with its id, the actor and the file it is about, the kind of change and the node it touches, its
//! state and its two times in milliseconds, and nothing else: never the command, a name, a text or the idempotency key,
//! which the agent chose. The three texts that are shown (the actor, the file, the node id) are made safe once more
//! here, because a node id comes from an agent (rule U9).

use crate::fail::Fail;
use meldframe_host::approvals::Approval;
use meldframe_protocol::is_lower_hex;
use meldframe_text::{MAX_ACTOR, MAX_FILE_NAME, MAX_NODE_REF, identifier};
use serde_json::{Value, json};

/// The most bytes of the body of an answer: `{"decision":"approve"}` is 22.
pub(crate) const MAX_BODY: usize = 64;

/// The most approvals one list answers: a workspace holds at most this many open ones (`Approvals::MAX_OPEN_PER_WORKSPACE`).
pub(crate) const MAX_LISTED: usize = 100;

/// The shape of an approval id: `apr_` and 32 lower-case hexadecimal digits, as `Approvals` makes them. Anything else
/// is refused before the state machine is asked, so a long or odd id costs a comparison.
pub(crate) fn valid_id(id: &str) -> bool {
    id.strip_prefix("apr_")
        .is_some_and(|hex| hex.len() == 32 && is_lower_hex(hex))
}

/// An approval as the screen shows it.
pub(crate) fn view(a: &Approval) -> Value {
    json!({
        "id": a.id,
        "actor": identifier(&a.actor, MAX_ACTOR, MAX_ACTOR),
        "file": identifier(&a.file, MAX_FILE_NAME, MAX_FILE_NAME),
        "kind": a.kind.as_str(),
        "nodeId": identifier(&a.node_id, MAX_NODE_REF, MAX_NODE_REF * 4),
        "state": a.state.as_str(),
        "createdAt": a.created_at,
        "expiresAt": a.expires_at,
    })
}

/// The answer a body gives: `true` for `approve`, `false` for `deny`. The body is exactly one object with one member
/// `decision`, up to white space between its tokens: another member, a repeated `decision`, an escape in the word, another
/// word, a non-object and anything after the object are refused, because a decision lets an agent delete something and
/// a guess about what the person meant is not safe. A repeated member would read as its last copy, so the body is also
/// compared with the one text it could be.
pub(crate) fn parse_decision(bytes: &[u8]) -> Result<bool, Fail> {
    const FORM: &str =
        "the body is {\"decision\": \"approve\"} or {\"decision\": \"deny\"}, and nothing else";
    let refused = || Fail::BadRequest(FORM);
    let body: Value = serde_json::from_slice(bytes).map_err(|_| refused())?;
    let approved = match body.get("decision").and_then(Value::as_str) {
        Some("approve") => true,
        Some("deny") => false,
        _ => return Err(refused()),
    };
    let only = if approved {
        &br#"{"decision":"approve"}"#[..]
    } else {
        &br#"{"decision":"deny"}"#[..]
    };
    let squeezed: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if squeezed != only {
        return Err(refused());
    }
    Ok(approved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_apr_and_32_lower_case_hex_digits_and_nothing_else() {
        assert!(valid_id("apr_0123456789abcdef0123456789abcdef"));
        let wrong = [
            "",
            "apr_",
            "apr_0123456789abcdef0123456789abcde",
            "apr_0123456789abcdef0123456789abcdef0",
            "apr_0123456789ABCDEF0123456789abcdef",
            "APR_0123456789abcdef0123456789abcdef",
            "apr_0123456789abcdef0123456789abcdeg",
            "apr_0123456789abcdef0123456789abcde\u{202e}",
            "apr_0123456789abcdef0123456789abcdef\0",
            " apr_0123456789abcdef0123456789abcdef",
            "../apr_0123456789abcdef0123456789abcdef",
        ];
        for id in wrong {
            assert!(!valid_id(id), "{id:?}");
        }
    }

    #[test]
    fn a_body_is_one_decision_and_nothing_else() {
        for (body, want) in [
            (r#"{"decision":"approve"}"#, true),
            (r#"{"decision":"deny"}"#, false),
            (" {\n\"decision\" : \"deny\"\t}\n", false),
        ] {
            assert_eq!(parse_decision(body.as_bytes()).ok(), Some(want), "{body:?}");
        }
        let wrong = [
            "",
            " ",
            "{}",
            "null",
            "approve",
            r#""approve""#,
            r#"["approve"]"#,
            r#"{"decision":"Approve"}"#,
            r#"{"decision":"approve "}"#,
            r#"{"decision":"app rove"}"#,
            r#"{"decision":"always"}"#,
            r#"{"decision":true}"#,
            r#"{"decision":null}"#,
            r#"{"decision":["approve"]}"#,
            r#"{"decision":"approve","note":"x"}"#,
            r#"{"decision":"approve","decision":"deny"}"#,
            r#"{"decision":"deny","decision":"approve"}"#,
            r#"{"decision":"appr\u006fve"}"#,
            r#"{"decision":"approve"} {"decision":"approve"}"#,
            r#"{"decision":"approve"}x"#,
            r#"{"decision":"approve""#,
            "\u{feff}{\"decision\":\"approve\"}",
        ];
        for body in wrong {
            assert!(parse_decision(body.as_bytes()).is_err(), "{body:?}");
        }
    }
}
