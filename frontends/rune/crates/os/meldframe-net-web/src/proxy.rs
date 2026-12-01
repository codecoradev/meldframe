//! What the page's own server (the development proxy of `scripts/proxy.mjs`) asks of a request, with no browser: pure, so that
//! it is tested natively and the `fetch` that is wasm only has nothing to decide.

use meldframe_net_core::{Answer, Method, NoAnswer};

/// The header the proxy puts on an answer it made up because the server did not answer (a lost connection, not a refusal).
pub(crate) const PROXY_FAILURE_HEADER: &str = "x-meldframe-proxy";

/// Whether `text` is an error of the Meldframe server: a JSON object with an `error`, which is how every route of the server says
/// no. A 502, 503 or 504 that is not (HTML from a reverse proxy, an empty body) is a gateway's word, not the server's.
fn is_server_error(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text).is_ok_and(|v| v.get("error").is_some())
}

/// What an answer is, from its status, the proxy's marker header and its text: an answer the proxy made up is no answer, and
/// neither is a 502, 503 or 504 that the server did not write (a reverse proxy in front of it). The app layer then sees a lost
/// connection and sends the op again, where a refusal would have made it retry a few times and give the edit up.
pub(crate) fn answer_of(
    status: u16,
    marker: Option<&str>,
    text: String,
) -> Result<Answer, NoAnswer> {
    if marker.is_some() || (matches!(status, 502..=504) && !is_server_error(&text)) {
        return Err(NoAnswer);
    }
    Ok((status, text))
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
        // The same statuses from the server itself are the server's word when they say so in JSON (next test).
        assert_eq!(answer_of(502, None, "bad".into()), Err(NoAnswer));
        assert_eq!(answer_of(200, None, "{}".into()), Ok((200, "{}".into())));
        assert_eq!(
            answer_of(404, None, String::new()),
            Ok((404, String::new()))
        );
    }

    #[test]
    fn a_gateway_error_with_no_json_error_is_no_answer_and_the_servers_own_is_its_word() {
        // A reverse proxy in front of the server says 502, 503 or 504 in HTML or in nothing; the server says its own in JSON, with
        // an `error` that the app layer reads (a retryable 503 stays a refusal the app retries by its own rules).
        let own = r#"{"error":{"code":"busy","retryable":true}}"#;
        for status in [502, 503, 504] {
            for gateway in ["<h1>Bad Gateway</h1>", "", r#"{"x":1}"#, "[1]"] {
                assert_eq!(answer_of(status, None, gateway.into()), Err(NoAnswer));
            }
            assert_eq!(
                answer_of(status, None, own.into()),
                Ok((status, own.into()))
            );
        }
        // Other statuses are read as they are, whatever the body is.
        assert_eq!(
            answer_of(500, None, "oops".into()),
            Ok((500, "oops".into()))
        );
        assert_eq!(
            answer_of(401, None, String::new()),
            Ok((401, String::new()))
        );
    }
}
