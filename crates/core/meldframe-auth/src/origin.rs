//! The `Origin` rule and the public origin it is judged against (ADR-0022), the cross-site check of a request that
//! authenticates by cookie.
//!
//! A browser sends the cookie of a person on any request the page of another site makes, so a request that
//! changes something, or that opens a socket, must prove it comes from the page of this server: an `Origin` equal
//! to the configured public origin, byte for byte, or, when the browser sent none, fetch metadata that says
//! `same-origin`. Nothing here reads a header map, an environment or a clock: the caller hands over the values.

use crate::cookie::{LOGIN_COOKIE, LOGIN_COOKIE_PLAIN, SESSION_COOKIE, SESSION_COOKIE_PLAIN};
use std::fmt;

/// Why a text is not a public origin. It says what is wrong and never repeats the text, which may hold a secret
/// that was pasted by mistake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginError(&'static str);

impl fmt::Display for OriginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a public origin: {}", self.0)
    }
}

impl std::error::Error for OriginError {}

/// The origin the editor and the API are served from, which the browser writes in an `Origin` header: scheme, host
/// and, unless it is the scheme's own, port, in the one spelling a browser serializes (lower case, no trailing dot,
/// no path, no user and password). It is configuration the caller supplies; a text in any other spelling is refused
/// here, because it would never equal what a browser sends and the editor would be locked out with no word why.
///
/// Where the scheme is https the host is a DNS name (no address in any spelling); plain http is for the
/// development server on `localhost`, `127.0.0.1` or `[::1]` alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicOrigin {
    text: String,
    secure: bool,
}

impl PublicOrigin {
    /// The public origin written as `text`, if `text` is exactly one origin in its canonical spelling.
    pub fn parse(text: &str) -> Result<Self, OriginError> {
        let (secure, rest) = match (text.strip_prefix("https://"), text.strip_prefix("http://")) {
            (Some(rest), _) => (true, rest),
            (None, Some(rest)) => (false, rest),
            (None, None) => return Err(OriginError("it starts with neither https:// nor http://")),
        };
        let (host, tail) = match rest.strip_prefix('[') {
            Some(inner) => match inner.find(']') {
                Some(close) => rest.split_at(close + 2),
                None => return Err(OriginError("a bracket is not closed")),
            },
            None => rest.split_at(rest.find(':').unwrap_or(rest.len())),
        };
        if !tail.is_empty() {
            let Some(port) = tail.strip_prefix(':') else {
                return Err(OriginError("something follows the host that is not a port"));
            };
            if !meldframe_text::port_number(port, Some(if secure { 443 } else { 80 })) {
                return Err(OriginError(
                    "the port is not 1 to 65535 or is the scheme's own",
                ));
            }
        }
        let host_ok = if secure {
            meldframe_text::dns_name(host, 1)
        } else {
            matches!(host, "localhost" | "127.0.0.1" | "[::1]")
        };
        if !host_ok {
            return Err(OriginError(if secure {
                "the host is not a lower case DNS name (an address is not one)"
            } else {
                "plain http is for localhost, 127.0.0.1 and [::1] only"
            }));
        }
        Ok(PublicOrigin {
            text: text.to_owned(),
            secure,
        })
    }

    /// The origin as a browser writes it, which is what an `Origin` header must equal.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The name of the session cookie of this origin: [`SESSION_COOKIE`] where it is https, [`SESSION_COOKIE_PLAIN`]
    /// where it is plain http on loopback.
    pub fn session_cookie(&self) -> &'static str {
        if self.secure {
            SESSION_COOKIE
        } else {
            SESSION_COOKIE_PLAIN
        }
    }

    /// The name of the login cookie of this origin, by the same rule: [`LOGIN_COOKIE`] where it is https,
    /// [`LOGIN_COOKIE_PLAIN`] where it is plain http on loopback.
    pub fn login_cookie(&self) -> &'static str {
        if self.secure {
            LOGIN_COOKIE
        } else {
            LOGIN_COOKIE_PLAIN
        }
    }

    /// Whether the origin is https, so that a cookie it sets is `Secure` (a plain http origin is development on
    /// loopback, where a `Secure` cookie would never come back).
    pub fn is_secure(&self) -> bool {
        self.secure
    }
}

/// Whether the request that authenticates by cookie comes from the page of `public`: `origin` and `fetch_site` are
/// the values of the `Origin` and `Sec-Fetch-Site` headers, one for each header line, as bytes.
///
/// An `Origin` that is there decides, and is the public origin byte for byte or the request is refused: a different
/// scheme, port, host or case, a trailing dot or slash, a path, a name and password, `null` and an empty value are
/// not it, and neither is a header that is repeated, whatever its copies say (a browser sends one). Without any
/// `Origin` the request is accepted only when there is exactly one `Sec-Fetch-Site` header and it is `same-origin`,
/// as a browser writes it. The fetch metadata is not looked at when there is an `Origin`.
pub fn origin_ok<'a>(
    public: &PublicOrigin,
    origin: impl IntoIterator<Item = &'a [u8]>,
    fetch_site: impl IntoIterator<Item = &'a [u8]>,
) -> bool {
    let mut origin = origin.into_iter();
    match (origin.next(), origin.next()) {
        (Some(one), None) => one == public.text.as_bytes(),
        (Some(_), Some(_)) => false,
        (None, _) => {
            let mut site = fetch_site.into_iter();
            matches!((site.next(), site.next()), (Some(b"same-origin"), None))
        }
    }
}

/// Whether a request that authenticates by cookie is held to [`origin_ok`]: every request but a GET or a HEAD (the
/// method as written, so `get` is not a GET), and every request that asks to upgrade the connection, which is how a
/// WebSocket opens and which the same-origin policy does not stop.
pub fn origin_required(method: &str, upgrade: bool) -> bool {
    upgrade || !matches!(method, "GET" | "HEAD")
}
