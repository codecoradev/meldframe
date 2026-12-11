//! A failed call of a route: the status, the stable code and the JSON body.

use crate::Reply;
use axum::http::StatusCode;
use serde_json::{Value, json};

/// A failed call: the status, the stable code and the JSON body.
pub(crate) struct Fail {
    pub(crate) status: StatusCode,
    #[cfg_attr(
        not(any(feature = "activity", feature = "checkpoints")),
        allow(
            dead_code,
            reason = "only the call log of the activity routes reads the code"
        )
    )]
    pub(crate) code: String,
    pub(crate) body: Value,
}

impl Fail {
    pub(crate) fn new(status: StatusCode, code: &str, message: &str, retryable: bool) -> Self {
        let error = json!({"code": code, "message": message, "retryable": retryable});
        Fail {
            status,
            code: code.to_owned(),
            body: json!({"error": error}),
        }
    }

    pub(crate) fn invalid(message: &str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid", message, false)
    }
}

impl From<Reply> for Fail {
    fn from(r: Reply) -> Self {
        let code = r.body["error"]["code"].as_str().unwrap_or("internal");
        Fail {
            status: r.status,
            code: code.to_owned(),
            body: r.body,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Failure;
    use meldframe_host::Refusal;

    #[test]
    fn a_failure_has_the_status_the_code_and_the_error_body() {
        let f = Fail::new(StatusCode::CONFLICT, "key_reused", "used before", true);
        assert_eq!(f.status, StatusCode::CONFLICT);
        assert_eq!(f.code, "key_reused");
        assert_eq!(
            f.body,
            json!({"error": {"code": "key_reused", "message": "used before", "retryable": true}})
        );
    }

    #[test]
    fn invalid_is_a_400_that_cannot_work_later() {
        let f = Fail::invalid("a batch number is a whole number");
        assert_eq!(f.status, StatusCode::BAD_REQUEST);
        assert_eq!(f.code, "invalid");
        assert_eq!(
            f.body["error"]["message"],
            "a batch number is a whole number"
        );
        assert_eq!(f.body["error"]["retryable"], false);
    }

    #[test]
    fn a_reply_keeps_its_status_and_body_and_names_its_code() {
        let refusal = Refusal::Invalid {
            reason: "no".into(),
        };
        let reply = Reply::failure(&Failure::Refused(refusal));
        let (status, body) = (reply.status, reply.body.clone());
        let f = Fail::from(reply);
        assert_eq!((f.status, f.code.as_str()), (status, "invalid"));
        assert_eq!(f.body, body);
    }

    #[test]
    fn a_reply_with_no_error_code_is_internal() {
        let f = Fail::from(Reply::accepted(&[]));
        assert_eq!(f.code, "internal");
    }
}
