//! The body of a tool's answer: the shape of a tool error, the words of a refused call and the reading of the arguments.

use crate::Reply;
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// A tool's answer: the body of a success, or the body of a tool error.
pub(crate) type Body = Result<Value, Value>;

/// The body of a tool error: `{"ok": false, "error": {"code", "message", "retryable"}}`.
pub(crate) fn error(code: &str, message: impl Into<String>, retryable: bool) -> Value {
    json!({"ok": false, "error": {"code": code, "message": message.into(), "retryable": retryable}})
}

/// A tool error with the code `invalid`: the call cannot work as it was sent.
pub(crate) fn invalid(message: impl Into<String>) -> Value {
    error("invalid", message, false)
}

/// A refused call, as the one handler words it: the same code, message and extras as REST.
pub(crate) fn failed(reply: &Reply) -> Value {
    json!({"ok": false, "error": reply.body["error"]})
}

/// The arguments of a call as the type its input schema describes, or the `bad_request` tool error.
pub(crate) fn args<T: for<'de> Deserialize<'de>>(a: Map<String, Value>) -> Result<T, Value> {
    serde_json::from_value(Value::Object(a)).map_err(|e| {
        error(
            "bad_request",
            format!("the arguments do not fit the tool's input schema: {e}"),
            false,
        )
    })
}

/// A tool error as the result of a call (`isError` set), for a tool that answers with `CallToolResult`.
#[cfg(any(feature = "assets", feature = "export", feature = "variables-import"))]
pub(crate) fn failure(code: &str, message: &str, retryable: bool) -> rmcp::model::CallToolResult {
    rmcp::model::CallToolResult::structured_error(error(code, message, retryable))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Failure;
    use meldframe_host::Refusal;

    #[test]
    fn an_error_names_the_code_the_words_and_whether_to_try_again() {
        assert_eq!(
            error("E_X", "no such thing", true),
            json!({"ok": false, "error": {"code": "E_X", "message": "no such thing", "retryable": true}})
        );
        assert_eq!(
            error("E_X", String::from("owned"), false)["error"]["message"],
            "owned"
        );
    }

    #[test]
    fn invalid_is_the_error_with_the_code_invalid_that_cannot_work_later() {
        assert_eq!(invalid("bad"), error("invalid", "bad", false));
    }

    #[test]
    fn a_refused_call_keeps_the_error_object_of_the_reply() {
        let reply = Reply::failure(&Failure::Refused(Refusal::Invalid {
            reason: "no".into(),
        }));
        let body = failed(&reply);
        assert_eq!(body["ok"], false);
        assert_eq!(body["error"], reply.body["error"]);
    }

    #[test]
    fn arguments_that_do_not_fit_are_a_bad_request_with_the_reason() {
        #[derive(Deserialize, Debug)]
        #[serde(deny_unknown_fields)]
        struct Shape {
            #[allow(dead_code)]
            file: String,
        }
        let mut a = Map::new();
        a.insert("file".into(), json!("f"));
        assert!(args::<Shape>(a.clone()).is_ok());
        a.insert("extra".into(), json!(1));
        let e = args::<Shape>(a).unwrap_err();
        assert_eq!(e["ok"], false);
        assert_eq!(e["error"]["code"], "bad_request");
        let message = e["error"]["message"].as_str().unwrap();
        assert!(
            message.starts_with("the arguments do not fit the tool's input schema: "),
            "{message}"
        );
        assert!(message.contains("extra"), "{message}");
    }

    #[cfg(any(feature = "assets", feature = "export", feature = "variables-import"))]
    #[test]
    fn a_failure_is_an_error_result_with_the_same_body() {
        let r = failure("E_Y", "words", false);
        assert_eq!(r.is_error, Some(true));
        assert_eq!(r.structured_content, Some(error("E_Y", "words", false)));
    }
}
