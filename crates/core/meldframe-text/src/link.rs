//! The rule for the text of a link (E8.4.2, box 2): what text a link is written in ([`check_text`]), which address may be opened
//! in another tab ([`check_url`]) and whether a link is of the page's own origin ([`same_origin`]). It is the one reader of a link
//! for the app layer's link rule (`meldframe-app`, `link_rule`: whether a link may be opened, from where its text came from) and
//! for the browser's bridge (`meldframe-browser-io`), which looks at an address again in the one place a tab is opened.
//!
//! The rule is stricter than a browser's and is a function of its own, so that every hostile form can be tried against it. A link
//! is written in the printable ASCII and is at most 2,048 bytes: no space, control or hidden character and no non-ASCII character
//! anywhere (a host with one can look like another), so a path is escaped with `%` and a host is written in letters and digits. An
//! address that may be opened in another tab is `https` with a plain ASCII host of at least two labels that does not end in a name
//! space set aside for local, private or example use ([`RESERVED`]), and nothing a parser could read two ways: no name and password
//! in front of the host, no port, no backslash. What no rule on text can know: a name that a public DNS answers with a local address
//! (`127.0.0.1.nip.io`), and a name that only looks like another (`paypa1`): the constants of the program are chosen, and this rule
//! does not choose them.
use crate::port_number;

/// Why a link is not one that may be opened: its text ([`check_text`]) or its address ([`check_url`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefused {
    Empty,
    TooLong,
    /// A character outside the printable ASCII: a space, a control or hidden character, a right-to-left override, a letter with an
    /// accent. The URL must be written as ASCII (a path escaped with `%`, a host in letters and digits).
    NotPlain,
    /// Not `https://`: `javascript:`, `data:`, `blob:`, `file:`, `http:`, `mailto:`, `//host` and `https:host` all end here.
    Scheme,
    /// A name and a password in front of the host (`https://good.example@evil.example`), a port or a backslash.
    Authority,
    /// A host that is empty, an IP address, a single label (`localhost` among them), a name in a space set aside for local or
    /// private use ([`RESERVED`]), a label that is empty, too long, starts or ends with `-`, or begins with `xn--`.
    Host,
}

/// The ends of a host that are refused: names set aside for local and private use (`localhost`, `local`, `internal`,
/// `localdomain`, `home.arpa`, `lan`), for tests and examples (`test`, `example`, `invalid`) and for Tor (`onion`). A host is
/// refused when it is one of these or ends in a dot and one of these.
pub const RESERVED: [&str; 10] = [
    "localhost",
    "local",
    "internal",
    "localdomain",
    "home.arpa",
    "test",
    "example",
    "invalid",
    "onion",
    "lan",
];

/// The most bytes of a link.
pub const MAX_LINK_BYTES: usize = 2048;

/// Whether `link` is text a link is written in: not empty, at most [`MAX_LINK_BYTES`], and no character outside the printable
/// ASCII (`!` to `~`), so no space, control or hidden character and no non-ASCII character anywhere. The first failing rule is the
/// one reported, and a huge text is refused by its length before it is walked.
pub fn check_text(link: &str) -> Result<(), LinkRefused> {
    if link.is_empty() {
        return Err(LinkRefused::Empty);
    }
    if link.len() > MAX_LINK_BYTES {
        return Err(LinkRefused::TooLong);
    }
    if !link.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(LinkRefused::NotPlain);
    }
    Ok(())
}

/// Whether `url` is an address that may be opened in another tab: a link's text ([`check_text`]), then `https://` and a plain
/// host, with nothing a parser could read two ways (see the top of this module).
pub fn check_url(url: &str) -> Result<(), LinkRefused> {
    check_text(url)?;
    let rest = match url.split_at_checked(8) {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https://") => rest,
        _ => return Err(LinkRefused::Scheme),
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.contains(['@', ':', '[']) || url.contains('\\') {
        return Err(LinkRefused::Authority);
    }
    check_host(authority)
}

fn check_host(host: &str) -> Result<(), LinkRefused> {
    let labels: Vec<&str> = host.split('.').collect();
    let label_ok = |l: &&str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && !l.to_ascii_lowercase().starts_with("xn--")
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let last = labels.last().copied().unwrap_or("");
    // An address is digits and dots (or a number in one piece or in hex): the last label of a name has a letter, and is not `0x..`.
    let numeric =
        last.bytes().all(|b| b.is_ascii_digit()) || last.to_ascii_lowercase().starts_with("0x");
    let lower = host.to_ascii_lowercase();
    let reserved = RESERVED
        .iter()
        .any(|r| lower == *r || lower.ends_with(&format!(".{r}")));
    if labels.len() < 2 || !labels.iter().all(label_ok) || numeric || reserved || host.len() > 253 {
        return Err(LinkRefused::Host);
    }
    Ok(())
}

/// Whether `link` is of the page's own `origin`: an `http` or `https` address whose scheme, host and port are the origin's, or a
/// reference with no scheme (`/path`, `./x`, `../y`, `?q`, `#frag`) on a page that has an origin. `origin` is the page's origin
/// as a browser serializes it (`location.origin`: `https://example.org`, `http://127.0.0.1:8080`; `null` for a page that has
/// none). Origins are compared as a browser compares them: the scheme and the host without regard to case, and a port that is
/// the scheme's own written or not.
///
/// The answer is `false` for whatever is not plainly that: a text that is not a link's ([`check_text`]), an origin that is not
/// one origin and nothing else (`https://example.org/`, `null`, empty), a name and a password in front of the host, a backslash, a
/// percent sign or another character a browser rewrites in a host, an address that starts with `//` (it names another host), and
/// a reference with no scheme on a page that has no origin. Such a link is of another origin as far as this rule is concerned:
/// the caller goes on to [`check_url`], and nothing is opened on the strength of a reading a browser might not share.
pub fn same_origin(link: &str, origin: &str) -> bool {
    if check_text(link).is_err() {
        return false;
    }
    let Some(page) = read_origin(origin) else {
        return false;
    };
    match address(link) {
        Some(address) => address == page,
        None => reference(link),
    }
}

/// The origin a page's text names, if it is one origin and nothing else.
fn read_origin(text: &str) -> Option<Address<'_>> {
    let (secure, rest) = scheme(text)?;
    address_of(secure, rest)
}

/// The origin of the `http://` or `https://` address `link` starts with, if its host and port are written the one way this reads.
fn address(link: &str) -> Option<Address<'_>> {
    let (secure, rest) = scheme(link)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    address_of(secure, &rest[..end])
}

/// `text` past its scheme, and whether that scheme is `https` (`http` otherwise), whatever the case of its letters.
fn scheme(text: &str) -> Option<(bool, &str)> {
    if text
        .get(..8)
        .is_some_and(|head| head.eq_ignore_ascii_case("https://"))
    {
        Some((true, &text[8..]))
    } else if text
        .get(..7)
        .is_some_and(|head| head.eq_ignore_ascii_case("http://"))
    {
        Some((false, &text[7..]))
    } else {
        None
    }
}

/// The host and port of an authority (`host[:port]`, or `[`::1`][:port]` for an address in brackets), if it is written as a
/// browser serializes an origin: a host of letters, digits, `.`, `-` and `_`, and a port as [`port_number`] reads one. The port
/// is the scheme's own when none is written.
fn address_of(secure: bool, authority: &str) -> Option<Address<'_>> {
    let (host, port) = match authority.strip_prefix('[') {
        Some(inner) => {
            let (brackets, after) = inner.split_once(']')?;
            if !brackets
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
            {
                return None;
            }
            let port = if after.is_empty() {
                ""
            } else {
                after.strip_prefix(':')?
            };
            (&authority[..brackets.len() + 2], port)
        }
        None => {
            let (host, port) = authority.split_once(':').unwrap_or((authority, ""));
            if !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return None;
            }
            (host, port)
        }
    };
    if host.is_empty() {
        return None;
    }
    let port = if port.is_empty() {
        if secure { 443 } else { 80 }
    } else if port_number(port, None) {
        port.parse().ok()?
    } else {
        return None;
    };
    Some(Address { secure, host, port })
}

/// Whether `link` is a reference with no scheme, which a browser resolves against the page's own address: its first segment (up
/// to the first `/`, `?` or `#`) has no `:`, so `javascript:` and every other scheme is not one, it does not start with `//`,
/// which names another host, and it has no backslash, which a browser reads as `/`.
fn reference(link: &str) -> bool {
    let first = link.split(['/', '?', '#']).next().unwrap_or("");
    !first.contains(':') && !link.starts_with("//") && !link.contains('\\')
}

/// An origin as the rule reads it: the kind of scheme, the host and the port (the scheme's own when none is written).
#[derive(Debug, Clone, Copy)]
struct Address<'a> {
    secure: bool,
    host: &'a str,
    port: u16,
}

impl PartialEq for Address<'_> {
    /// As a browser compares origins: the scheme, the port and the host, the host without regard to case.
    fn eq(&self, other: &Self) -> bool {
        self.secure == other.secure
            && self.port == other.port
            && self.host.eq_ignore_ascii_case(other.host)
    }
}

impl Eq for Address<'_> {}
