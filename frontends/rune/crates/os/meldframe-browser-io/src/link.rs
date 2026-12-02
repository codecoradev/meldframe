//! The rule for an external link: what may be opened in another tab, and the one way to make a link that can be.
//!
//! What holds, and what does not. The rule ([`check_url`]) runs on every [`Link`] that is made, so no link has a scheme that runs
//! code, a host that is an address or a name set aside for local use, or a form a parser could read two ways. A [`Link`] is made
//! from a `&'static str` ([`Link::from_constant`]), which the type holds a borrowed text of the run (a `String` of a model's
//! words, a file's) out of (a `compile_fail` test below holds that), and the workspace's clippy configuration forbids `leak`
//! (`frontends/rune/clippy.toml`), the one way to make such a text `'static`. Both are conventions that a determined programmer can
//! step round; what is left then is the rule alone. The same holds for `io_open` of `meldframe-web-rune`, which takes text from a
//! script of the page and checks it with the rule and nothing else. No code of the shell makes a link from text it was given.
//!
//! The rule is stricter than a browser's and is a function of its own, so that every hostile form can be tried against it. A link
//! is `https` with a plain ASCII host of at least two labels that does not end in a name space set aside for local, private or
//! example use ([`RESERVED`]), and nothing a parser could read two ways: no name and password in front of the host, no port, no
//! backslash, no whitespace, control or hidden character, no non-ASCII character anywhere (a host with one can look like
//! another), no IP address, no single label (so no `localhost`), no `xn--` label, at most 2,048 bytes. What no rule on text can
//! know: a name that a public DNS answers with a local address (`127.0.0.1.nip.io`), and a name that only looks like another
//! (`paypa1`): the constants of the program are chosen, and this rule does not choose them.

/// Why a URL is not a link that may be opened.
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

/// Whether `url` is a link that may be opened, or why not.
pub fn check_url(url: &str) -> Result<(), LinkRefused> {
    if url.is_empty() {
        return Err(LinkRefused::Empty);
    }
    if url.len() > MAX_LINK_BYTES {
        return Err(LinkRefused::TooLong);
    }
    if !url.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(LinkRefused::NotPlain);
    }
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

/// A link that passed [`check_url`], made from a constant of the program (see the top of this module for what that holds).
///
/// ```compile_fail
/// // A borrowed text of the run is not `'static`, so it is not taken.
/// let text = String::from("https://docs.example.org/");
/// let _ = meldframe_browser_io::Link::from_constant(&text);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link(&'static str);

impl Link {
    /// The link of a constant, if it passes the rule.
    pub fn from_constant(url: &'static str) -> Result<Link, LinkRefused> {
        check_url(url).map(|()| Link(url))
    }

    /// The URL, as it was written.
    pub fn as_str(&self) -> &'static str {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_https_link_with_a_named_host_passes() {
        for url in [
            "https://docs.example.org/",
            "https://docs.example.org",
            "HTTPS://DOCS.EXAMPLE.ORG/A",
            "https://a.b.c.example.org/path/to?x=1&y=2#frag",
            "https://example.org?x=1",
            "https://example.org#top",
            "https://a-b.example.org/%E2%9C%93",
            "https://example.org/%0d%0a",
        ] {
            assert_eq!(check_url(url), Ok(()), "{url}");
        }
    }

    #[test]
    fn a_scheme_that_runs_code_or_reads_files_or_is_not_https_is_refused() {
        for url in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "javascript://example.org/%0aalert(1)",
            "data:text/html,<script>alert(1)</script>",
            "data:text/html;base64,PHNjcmlwdD4=",
            "blob:https://example.org/uuid",
            "file:///etc/passwd",
            "vbscript:msgbox(1)",
            "ftp://example.org/",
            "mailto:a@example.org",
            "http://example.org/",
            "https:example.org",
            "https:/example.org",
            "https:///example.org",
            "//evil.example/x",
            "/relative/path",
            "relative/path",
            "example.org",
            "?x=1",
            "#x",
            "ht tps://example.org",
            "https//example.org",
        ] {
            assert!(check_url(url).is_err(), "{url}");
        }
        assert_eq!(check_url("javascript:alert(1)"), Err(LinkRefused::Scheme));
        assert_eq!(check_url("//evil.example/x"), Err(LinkRefused::Scheme));
        assert_eq!(check_url("data:text/html,x"), Err(LinkRefused::Scheme));
    }

    #[test]
    fn a_host_that_hides_or_reads_two_ways_is_refused() {
        let authority = |url| assert_eq!(check_url(url), Err(LinkRefused::Authority), "{url}");
        authority("https://good.example@evil.example/");
        authority("https://evil.example@good.example/");
        authority("https://name:pass@example.org/");
        authority("https://good.example\\@evil.example/");
        authority("https://example.org\\.evil.example/");
        authority("https://example.org/a\\b");
        authority("https://example.org:8443/");
        authority("https://example.org:@evil.example/");
        authority("https://[::1]/");
        let plain = |url| assert_eq!(check_url(url), Err(LinkRefused::NotPlain), "{url}");
        plain("https://exa mple.org/");
        plain("https://example.org/a b");
        plain(" https://example.org/");
        plain("https://example.org/ ");
        plain("https://exa\u{202e}mple.org/");
        plain("https://exa\u{200b}mple.org/");
        plain("https://example.org/\u{202e}");
        plain("https://example.org/\n");
        plain("https://example.org/\t");
        plain("https://example.org/\0");
        plain("https://b\u{fc}cher.example/");
        plain("https://\u{430}pple.example/");
        plain("https://example.org/\u{2028}");
        let host = |url| assert_eq!(check_url(url), Err(LinkRefused::Host), "{url}");
        host("https://127.0.0.1/");
        host("https://10.0.0.1/x");
        host("https://2130706433/");
        host("https://0x7f.0.0.1/");
        host("https://0x7f000001/");
        host("https://localhost/");
        host("https://LOCALHOST/");
        host("https://intranet/");
        host("https://example.org./");
        host("https://.example.org/");
        host("https://a..example.org/");
        host("https://-a.example.org/");
        host("https://a-.example.org/");
        host("https://a_b.example.org/");
        host("https://xn--bcher-kva.example/");
        host("https://XN--bcher-kva.example/");
        host("https://example.org*/");
        host("https:///");
        host("https://");
        assert_eq!(
            check_url(&format!("https://{}.example.org/", "a".repeat(64))),
            Err(LinkRefused::Host)
        );
        assert_eq!(
            check_url(&format!("https://{}.example.org/", "a".repeat(63))),
            Ok(())
        );
        assert_eq!(
            check_url(&format!(
                "https://{}/",
                (0..5).map(|_| "a".repeat(60)).collect::<Vec<_>>().join(".")
            )),
            Err(LinkRefused::Host)
        );
    }

    #[test]
    fn a_very_long_link_is_refused_and_one_at_the_limit_is_not() {
        let at = format!(
            "https://example.org/{}",
            "a".repeat(MAX_LINK_BYTES - "https://example.org/".len())
        );
        assert_eq!(at.len(), MAX_LINK_BYTES);
        assert_eq!(check_url(&at), Ok(()));
        assert_eq!(check_url(&format!("{at}a")), Err(LinkRefused::TooLong));
        assert_eq!(check_url(&"a".repeat(1_000_000)), Err(LinkRefused::TooLong));
        assert_eq!(check_url(""), Err(LinkRefused::Empty));
    }

    #[test]
    fn a_link_is_made_of_a_constant_that_passes_and_keeps_it_as_written() {
        let link = Link::from_constant("https://docs.example.org/a").expect("a link");
        assert_eq!(link.as_str(), "https://docs.example.org/a");
        assert_eq!(
            Link::from_constant("javascript:alert(1)"),
            Err(LinkRefused::Scheme)
        );
    }

    #[test]
    fn a_host_in_a_name_space_set_aside_for_local_or_private_use_or_for_examples_is_refused() {
        for host in [
            "x.localhost",
            "A.LOCALHOST",
            "a.b.localhost",
            "printer.local",
            "foo.Local",
            "a.internal",
            "a.b.internal",
            "a.localdomain",
            "router.home.arpa",
            "home.arpa",
            "a.test",
            "docs.test",
            "a.example",
            "a.invalid",
            "a.onion",
            "a.lan",
            "x.y.lan",
        ] {
            assert_eq!(
                check_url(&format!("https://{host}/")),
                Err(LinkRefused::Host),
                "{host}"
            );
        }
        // Only the end of a name counts: a label of the same word anywhere else is a name like any other.
        for host in [
            "localhost.example.org",
            "local.example.org",
            "test.example.org",
            "internal.example.org",
            "lan.example.org",
            "mylocal.org",
            "attest.org",
            "a.lanx.org",
            "a.arpa",
        ] {
            assert_eq!(check_url(&format!("https://{host}/")), Ok(()), "{host}");
        }
    }

    #[test]
    fn what_no_rule_can_know_is_not_claimed() {
        // A name that a public DNS answers with a local address, and a name that only looks like another: both are well-formed
        // names, and a rule on the text cannot tell them from the real ones. The constants of the program are chosen, not checked.
        assert_eq!(check_url("https://127.0.0.1.nip.io/"), Ok(()));
        assert_eq!(check_url("https://paypa1.example.org/"), Ok(()));
        assert_eq!(check_url("https://docs-meldframe.example.org/"), Ok(()));
    }

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn a_leaked_string_is_static_and_so_is_not_kept_out_by_the_type_but_the_rule_runs_on_it() {
        // `String::leak` makes a `&'static str` of a text of the run, which the type cannot tell from a constant: the workspace's
        // clippy configuration forbids the call, and the rule below is what holds when it is made anyway.
        assert_eq!(
            Link::from_constant(String::from("javascript:alert(1)").leak()),
            Err(LinkRefused::Scheme)
        );
        assert_eq!(
            Link::from_constant(String::from("https://x.localhost/").leak()),
            Err(LinkRefused::Host)
        );
        assert!(
            Link::from_constant(String::from("https://docs.example.org/x").leak()).is_ok(),
            "a plain https link passes whatever made it"
        );
    }
}
