//! What the page's own server (the development proxy of `scripts/proxy.mjs`) asks of a request, with no browser: pure, so that
//! it is tested natively and the `fetch` that is wasm only has nothing to decide.

use meldframe_net_core::Method;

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
}
