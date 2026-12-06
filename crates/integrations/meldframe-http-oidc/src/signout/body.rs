//! What both sign-out routes need of a request body: a media type, and a read that stops at a bound and at a time. A
//! route that takes a body says how many bytes it may be; a request that declares more, declares a length that does
//! not parse or twice, or has no length at all (`Transfer-Encoding`) is refused before a byte is read
//! ([`declared_over`], the one rule the sign-in routes use too).

pub(super) use crate::signin::declared_over;
use crate::signin::reply;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use std::time::Duration;

/// The media type of the logout body of a page.
pub(super) const JSON: &str = "application/json";
/// The media type of the back-channel call (OpenID Connect Back-Channel Logout 1.0, section 2.5).
pub(super) const FORM: &str = "application/x-www-form-urlencoded";

/// The most time a body may take to arrive, whole.
const READ_TIME: Duration = Duration::from_secs(5);

/// Whether the one `Content-Type` of the request is `want`, with no parameter but `charset=utf-8`, in any case.
pub(super) fn media_is(headers: &HeaderMap, want: &str) -> bool {
    let mut lines = headers.get_all(header::CONTENT_TYPE).iter();
    let (Some(line), None) = (lines.next(), lines.next()) else {
        return false;
    };
    let Ok(text) = line.to_str() else {
        return false;
    };
    let mut parts = text.split(';').map(str::trim);
    if !parts.next().is_some_and(|m| m.eq_ignore_ascii_case(want)) {
        return false;
    }
    parts.all(|p| p.replace(' ', "").eq_ignore_ascii_case("charset=utf-8"))
}

/// The body, at most `max` bytes, within the time. A body over the bound is a 413 and one that is too slow a 408.
pub(super) async fn read(body: Body, max: usize) -> Result<Bytes, Box<Response>> {
    match tokio::time::timeout(READ_TIME, axum::body::to_bytes(body, max)).await {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(_)) => Err(Box::new(too_large())),
        Err(_) => Err(Box::new(reply::error(
            StatusCode::REQUEST_TIMEOUT,
            "request_timeout",
            "the body did not arrive in time",
            true,
        ))),
    }
}

/// `413`: a body over the bound of the route (the sign-in routes take none, so their own words do not fit these).
pub(super) fn too_large() -> Response {
    reply::error(
        StatusCode::PAYLOAD_TOO_LARGE,
        "too_large",
        "the body is larger than this route reads",
        false,
    )
}

/// `415`: a body of another media type than the route reads.
pub(super) fn unsupported_media_type() -> Response {
    reply::error(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
        "this route does not read a body of that media type",
        false,
    )
}

/// `400`: a body that is not what the route reads.
pub(super) fn bad_request(message: &str) -> Response {
    reply::error(StatusCode::BAD_REQUEST, "bad_request", message, false)
}

/// `503`: the store or the provider could not answer; the caller may send the same request again.
pub(super) fn unavailable() -> Response {
    reply::error(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        "the identity service could not answer; try again",
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn with(name: &'static str, values: &[&'static str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for v in values {
            headers.append(name, HeaderValue::from_static(v));
        }
        headers
    }

    #[test]
    fn the_media_type_is_the_one_asked_for_alone_or_with_a_utf_8_charset() {
        for good in [
            "application/json",
            "Application/JSON",
            "application/json; charset=utf-8",
            "application/json;charset=UTF-8",
        ] {
            assert!(media_is(&with("content-type", &[good]), JSON), "{good}");
        }
        for bad in [
            "text/plain",
            "application/jsonp",
            "application/json; charset=latin1",
            "application/json; boundary=x",
            "application/json;",
            "application/x-www-form-urlencoded",
            "",
        ] {
            assert!(!media_is(&with("content-type", &[bad]), JSON), "{bad:?}");
        }
        assert!(!media_is(&HeaderMap::new(), JSON), "no media type");
        let two = with("content-type", &["application/json", "application/json"]);
        assert!(!media_is(&two, JSON), "two media types");
    }
}
