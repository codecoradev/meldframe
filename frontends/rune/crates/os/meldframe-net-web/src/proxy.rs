//! What the page's own server (the development proxy of `scripts/proxy.mjs`) asks of a request, with no browser: pure, so that
//! it is tested natively and the `fetch` that is wasm only has nothing to decide.

use meldframe_net_core::{Answer, Method, NoAnswer};

/// The header the proxy puts on an answer it made up because the server did not answer (a lost connection, not a refusal).
pub(crate) const PROXY_FAILURE_HEADER: &str = "x-meldframe-proxy";

/// What an answer is, from its status, the proxy's marker header and its text: an answer the proxy made up is no answer, so the
/// app layer sees a lost connection (and sends the op again) where a refusal would have made it give up.
pub(crate) fn answer_of(
    status: u16,
    marker: Option<&str>,
    text: String,
) -> Result<Answer, NoAnswer> {
    match marker {
        Some(_) => Err(NoAnswer),
        None => Ok((status, text)),
    }
}

/// The type a request's body says it has. A write says JSON: the proxy refuses any other write (a cross-site form cannot send
/// JSON), and `fetch` sends a string body as `text/plain` when it is not told better, so an op would be answered 415. A read has
/// no body and says nothing.
pub(crate) fn content_type(method: Method) -> Option<&'static str> {
    match method {
        Method::Get => None,
        Method::Put | Method::Post => Some("application/json"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_says_it_holds_json_and_a_read_says_nothing() {
        assert_eq!(content_type(Method::Post), Some("application/json"));
        assert_eq!(content_type(Method::Put), Some("application/json"));
        assert_eq!(content_type(Method::Get), None);
    }

    #[test]
    fn the_marker_is_the_one_the_proxy_script_sets() {
        // Two spellings of one name, in two languages: a change of one must fail here, not as a page that reads a refusal.
        let script = include_str!("../../../../apps/web-rune/scripts/proxy.mjs");
        assert!(script.contains(&format!("FAILURE_HEADER = '{PROXY_FAILURE_HEADER}'")));
    }

    #[test]
    fn an_answer_the_proxy_made_up_is_no_answer_and_one_of_the_server_is_read_as_it_is() {
        // The proxy says the server did not answer (502, or 504 for a silence) under its marker: read as the server's refusal, the
        // app layer would retry the op a few times and roll the edit back, though the server never saw it.
        assert_eq!(
            answer_of(502, Some("unreachable"), "x".into()),
            Err(NoAnswer)
        );
        assert_eq!(
            answer_of(504, Some("unreachable"), String::new()),
            Err(NoAnswer)
        );
        // The same statuses from the server itself are the server's word.
        assert_eq!(answer_of(502, None, "bad".into()), Ok((502, "bad".into())));
        assert_eq!(answer_of(200, None, "{}".into()), Ok((200, "{}".into())));
        assert_eq!(
            answer_of(404, None, String::new()),
            Ok((404, String::new()))
        );
    }
}
