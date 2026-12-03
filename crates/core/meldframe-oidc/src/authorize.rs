//! The authorization request: the URL the browser is sent to.
//!
//! Every value is percent-encoded on its own, down to everything but the unreserved set, so no value can add or end a
//! parameter. The two addresses (the provider's authorization endpoint and our callback) are held to one plain shape
//! before they go in, and the provider compares the redirect address as a string, so a strict shape costs nothing
//! and a loose one is how a request is sent somewhere it was not meant to go. What is accepted, and nothing else:
//!
//! - `https://` and a host that is a lower-case DNS name: at least two labels of `a-z 0-9 -` (none empty, none over
//!   63 bytes, none starting or ending with `-`), at most 253 bytes in all, and a last label that is not a number (all
//!   digits, or `0x` and hex digits), so no IP address in any spelling (`127.0.0.1`, `2130706433`, `0x7f.1`) and no
//!   bare name (`idp`) passes;
//! - or `http://` and exactly `localhost`, `127.0.0.1` or `[::1]` (development);
//! - an optional `:port` of 1 to 65535 written as a plain number (no sign, no leading zero);
//! - a path that is empty, or `/` and segments of `A-Z a-z 0-9 . _ ~ -` (none empty but a last one for a trailing
//!   slash, none `.` or `..`);
//! - no name or password, no fragment, no query, no `%`, no backslash, no whitespace or control character, no
//!   character outside ASCII, and no more than 2,048 bytes.

use crate::code::text_of_code;
use crate::login::Attempt;
use crate::pkce::PKCE_METHOD;

const MAX_ADDRESS: usize = 2048;
const MAX_CLIENT_ID: usize = 2048;
const MAX_SCOPES: usize = 16;
const MAX_SCOPE_BYTES: usize = 512;

/// What the authorization URL says besides the attempt: where, who, back to where, and what for.
#[derive(Debug, Clone, Copy)]
pub struct AuthorizeRequest<'a> {
    /// The provider's `authorization_endpoint` from its discovery document.
    pub endpoint: &'a str,
    /// Our client id at the provider.
    pub client_id: &'a str,
    /// The exact redirect address registered at the provider.
    pub redirect_uri: &'a str,
    /// The scope words, `openid` among them (ADR-0022 asks for `openid profile`).
    pub scope: &'a [&'a str],
}

/// The URL to send the browser to: `response_type=code`, the client, the redirect, the scope, the attempt's state and
/// nonce, and its S256 challenge, in this order, each once.
pub fn authorize_url(
    request: &AuthorizeRequest<'_>,
    attempt: &Attempt,
) -> Result<String, AuthorizeError> {
    if !plain_address(request.endpoint) {
        return Err(AuthorizeError::BadEndpoint);
    }
    if !plain_address(request.redirect_uri) {
        return Err(AuthorizeError::BadRedirectUri);
    }
    let id = request.client_id;
    if id.is_empty() || id.len() > MAX_CLIENT_ID || !id.bytes().all(|b| (0x21..=0x7e).contains(&b))
    {
        return Err(AuthorizeError::BadClientId);
    }
    let scope = scope_text(request.scope).ok_or(AuthorizeError::BadScope)?;
    let mut url = String::with_capacity(request.endpoint.len() + 512);
    url.push_str(request.endpoint);
    let challenge = attempt.challenge();
    let parameters = [
        ("response_type", "code"),
        ("client_id", id),
        ("redirect_uri", request.redirect_uri),
        ("scope", &scope),
        ("state", attempt.state()),
        ("nonce", attempt.nonce()),
        ("code_challenge", &challenge),
        ("code_challenge_method", PKCE_METHOD),
    ];
    for (i, (name, value)) in parameters.iter().enumerate() {
        url.push(if i == 0 { '?' } else { '&' });
        url.push_str(name);
        url.push('=');
        encode(value, &mut url);
    }
    Ok(url)
}

/// Everything but `A-Z a-z 0-9 - . _ ~` as `%XX` of each UTF-8 byte, in capitals.
fn encode(value: &str, out: &mut String) {
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
}

/// The scope words as one text: 1 to 16 distinct words of `A-Z a-z 0-9 . _ : / -`, `openid` one of them, and at most
/// 512 bytes with the separators. A word with a space, a quote, a backslash, `&`, `=`, `%`, `+` or `#` is no scope.
fn scope_text(words: &[&str]) -> Option<String> {
    let plain = |w: &&str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:/-".contains(&b))
    };
    let distinct = words
        .iter()
        .enumerate()
        .all(|(i, w)| !words[..i].contains(w));
    if words.is_empty() || words.len() > MAX_SCOPES || !words.iter().all(plain) || !distinct {
        return None;
    }
    let text = words.join(" ");
    (words.contains(&"openid") && text.len() <= MAX_SCOPE_BYTES).then_some(text)
}

/// Whether `address` has the shape described in the module's doc.
fn plain_address(address: &str) -> bool {
    if address.len() > MAX_ADDRESS {
        return false;
    }
    let (secure, rest) = match (
        address.strip_prefix("https://"),
        address.strip_prefix("http://"),
    ) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        _ => return false,
    };
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    host_and_port(authority, secure) && plain_path(path)
}

/// A host and an optional port. Over `http` the host is `localhost`, `127.0.0.1` or `[::1]` and nothing else; over
/// `https` it is a lower-case DNS name of non-empty labels (no IP in brackets).
fn host_and_port(authority: &str, secure: bool) -> bool {
    let (host, port) = if authority.starts_with('[') {
        // The one IPv6 address that is loopback, bracketed as a host is, and no other bracket.
        let Some(after) = authority.strip_prefix("[::1]") else {
            return false;
        };
        match (after, after.strip_prefix(':')) {
            ("", _) => ("[::1]", None),
            (_, Some(port)) => ("[::1]", Some(port)),
            _ => return false,
        }
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let port_ok = port.is_none_or(|p| {
        !p.is_empty()
            && p.len() <= 5
            && p.bytes().all(|b| b.is_ascii_digit())
            && !p.starts_with('0')
            && p.parse::<u32>().is_ok_and(|n| n <= 65535)
    });
    let host_ok = if secure {
        dns_name(host)
    } else {
        matches!(host, "localhost" | "127.0.0.1" | "[::1]")
    };
    host_ok && port_ok
}

/// A host as the module's doc says: two labels or more, a last label that is not a number, and the length caps.
fn dns_name(host: &str) -> bool {
    let label = |l: &&str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let labels: Vec<&str> = host.split('.').collect();
    let last = labels[labels.len() - 1];
    // The last label is what a URL parser reads to decide that a host is an IPv4 address in decimal, octal or hex.
    let number = last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
    host.len() <= 253 && labels.len() >= 2 && !number && labels.iter().all(label)
}

/// Empty, or `/` and segments of `A-Z a-z 0-9 . _ ~ -` with none empty (a last one may be, for a trailing slash) and
/// none `.` or `..`.
fn plain_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return path.is_empty();
    };
    let mut segments = rest.split('/').peekable();
    while let Some(segment) = segments.next() {
        let chars = segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b));
        let empty_in_the_middle = segment.is_empty() && segments.peek().is_some();
        if !chars || empty_in_the_middle || segment == "." || segment == ".." {
            return false;
        }
    }
    true
}

/// Why no authorization URL is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizeError {
    /// The provider's address is not a plain https (or loopback http) address.
    BadEndpoint,
    /// The callback address is not.
    BadRedirectUri,
    /// The client id is empty, over 2,048 bytes, or has a character that is not visible ASCII.
    BadClientId,
    /// The scope is not a list of plain, distinct words with `openid` among them.
    BadScope,
}

impl AuthorizeError {
    /// A stable code for a log line; the same text as `Display`. It repeats nothing of the input.
    pub fn code(&self) -> &'static str {
        match self {
            AuthorizeError::BadEndpoint => "authorize_endpoint_invalid",
            AuthorizeError::BadRedirectUri => "authorize_redirect_uri_invalid",
            AuthorizeError::BadClientId => "authorize_client_id_invalid",
            AuthorizeError::BadScope => "authorize_scope_invalid",
        }
    }
}

text_of_code!(AuthorizeError);
