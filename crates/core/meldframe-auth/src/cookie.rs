//! The session cookie and the rules a `Cookie` header is read under (ADR-0022).
//!
//! A header is read all the way or not at all: every pair of every line must be well formed, the session cookie
//! must be there once, and its value must be one to 64 cookie octets. A header that breaks a rule gives no
//! credential, even when the session cookie is in it, because a parser that read a malformed header differently
//! from a proxy in front of the server would be an opening. Nothing here reads a clock, a store or an environment.

use std::fmt;

/// The name of the session cookie where the public origin is https: the `__Host-` prefix makes a browser refuse a
/// cookie of this name that is not `Secure`, has a `Domain` or a `Path` other than `/`, so neither a plain
/// connection nor a sibling site can set it.
pub const SESSION_COOKIE: &str = "__Host-mf_sid";

/// The name of the session cookie where the public origin is plain http on a loopback name (development), which
/// cannot be `Secure`; nowhere else.
pub const SESSION_COOKIE_PLAIN: &str = "mf_sid";

/// The name of the login cookie where the public origin is https: it binds a login attempt to the browser that began it
/// (ADR-0022, "How a person signs in"), with the same `__Host-` guarantees as [`SESSION_COOKIE`].
pub const LOGIN_COOKIE: &str = "__Host-mf_login";

/// The name of the login cookie where the public origin is plain http on a loopback name (development).
pub const LOGIN_COOKIE_PLAIN: &str = "mf_login";

/// Most bytes of the value of the session cookie (a session id is 32 random bytes in base64url, 43).
pub const MAX_COOKIE_VALUE: usize = 64;

/// Most bytes of all the `Cookie` header lines of a request together; a header over it is refused unread.
pub const MAX_COOKIE_BYTES: usize = 8192;

/// Most cookies in all the `Cookie` header lines of a request together.
pub const MAX_COOKIE_PAIRS: usize = 64;

/// Why a `Cookie` header gave no credential. The text of the header is in none of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieError {
    /// More than [`MAX_COOKIE_BYTES`] bytes or [`MAX_COOKIE_PAIRS`] cookies.
    TooLarge,
    /// A line or a pair breaks the form `name=value` joined by `"; "`, a name is not a token, or a text is not
    /// visible ASCII.
    Malformed,
    /// The session cookie is there, and its value is not one to [`MAX_COOKIE_VALUE`] cookie octets.
    BadValue,
    /// The session cookie is there more than once.
    Repeated,
}

impl fmt::Display for CookieError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CookieError::TooLarge => "the cookie header is too large",
            CookieError::Malformed => "the cookie header is not well formed",
            CookieError::BadValue => "the session cookie has a value that is not allowed",
            CookieError::Repeated => "the session cookie is sent more than once",
        })
    }
}

impl std::error::Error for CookieError {}

/// A character of a cookie name: an RFC 9110 token character.
fn token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// A character of a cookie value (RFC 6265 `cookie-octet`): visible ASCII but not `"`, `,`, `;` and `\`.
fn cookie_octet(b: u8) -> bool {
    matches!(b, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e)
}

/// The value of the cookie `name` among the `Cookie` header lines of a request, as the bytes of the header values:
/// `Ok(None)` when there is none (no header, or only other cookies), `Ok(Some(value))` when it is there once, and an
/// error when any line breaks a rule.
///
/// A request may carry several lines (HTTP/2 may split one header), which are one list in the order they came, and
/// the size caps are on all of them together. The cookies are `name=value` pairs joined by a semicolon and one space,
/// the form every cookie jar writes and nothing looser: a pair has a name that is a token and a value of visible
/// ASCII with no space and no semicolon, so where a pair ends is never in doubt. The values of other cookies are not
/// read further (a quote or a comma in one is what another page on the host wrote, and no reason to refuse the
/// session). The name is matched whole and as written, cookie names being case sensitive, and the cookie that is
/// asked for must be there once with a value of one to [`MAX_COOKIE_VALUE`] cookie octets (no quotes, commas or
/// backslashes).
pub fn cookie_value<'a>(
    name: &str,
    lines: impl IntoIterator<Item = &'a [u8]>,
) -> Result<Option<&'a str>, CookieError> {
    let (mut bytes, mut pairs) = (0usize, 0usize);
    let mut found = None;
    for line in lines {
        bytes = bytes.saturating_add(line.len());
        if bytes > MAX_COOKIE_BYTES {
            return Err(CookieError::TooLarge);
        }
        // Space is allowed in the text only as part of "; ", which the pairs below check.
        if line.is_empty() || !line.iter().all(|b| (0x20..=0x7e).contains(b)) {
            return Err(CookieError::Malformed);
        }
        let text = std::str::from_utf8(line).map_err(|_| CookieError::Malformed)?;
        for pair in text.split("; ") {
            pairs += 1;
            if pairs > MAX_COOKIE_PAIRS {
                return Err(CookieError::TooLarge);
            }
            let (key, value) = pair.split_once('=').ok_or(CookieError::Malformed)?;
            let value_ok = value
                .bytes()
                .all(|b| (0x21..=0x7e).contains(&b) && b != b';');
            if key.is_empty() || !key.bytes().all(token_char) || !value_ok {
                return Err(CookieError::Malformed);
            }
            if key == name && found.replace(value).is_some() {
                return Err(CookieError::Repeated);
            }
        }
    }
    match found {
        Some(v) if v.is_empty() || v.len() > MAX_COOKIE_VALUE || !v.bytes().all(cookie_octet) => {
            Err(CookieError::BadValue)
        }
        found => Ok(found),
    }
}
