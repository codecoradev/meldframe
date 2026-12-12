//! The rule for the text of a link: what text a link is written in, which address may be opened in another tab, and whether a
//! link is of the page's own origin, each with the forms that went wrong before.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_text::{LinkRefused, MAX_LINK_BYTES, check_text, check_url, same_origin};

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
fn the_text_of_a_link_is_not_empty_not_long_and_printable_ascii() {
    assert_eq!(check_text(""), Err(LinkRefused::Empty));
    assert_eq!(check_text(&"a".repeat(MAX_LINK_BYTES)), Ok(()));
    assert_eq!(
        check_text(&"a".repeat(MAX_LINK_BYTES + 1)),
        Err(LinkRefused::TooLong)
    );
    // A huge text is refused by its length before it is walked.
    assert_eq!(
        check_text(&"a".repeat(1_000_000)),
        Err(LinkRefused::TooLong)
    );
    // A reference of the page's own origin is a link too, and its text is held to the same rule.
    assert_eq!(check_text("/a%20b"), Ok(()));
    assert_eq!(check_text("/a b"), Err(LinkRefused::NotPlain));
    assert_eq!(check_text("/caf\u{e9}"), Err(LinkRefused::NotPlain));
    assert_eq!(check_text("/a\u{202e}b"), Err(LinkRefused::NotPlain));
    // An address answers the same three first, before anything of the address is read.
    assert_eq!(check_url(""), check_text(""));
    assert_eq!(
        check_url(&format!(
            "https://example.org/{}",
            "a".repeat(MAX_LINK_BYTES)
        )),
        Err(LinkRefused::TooLong)
    );
    assert_eq!(check_url("/a b"), Err(LinkRefused::NotPlain));
    assert_eq!(check_url("/x"), Err(LinkRefused::Scheme));
}

#[test]
fn a_link_of_the_pages_own_origin_is_an_address_on_it_or_a_reference_with_no_scheme() {
    for link in [
        "https://example.org",
        "https://example.org/",
        "https://example.org/a/b?x=1#y",
        "HTTPS://EXAMPLE.ORG/A",
        "https://example.org:443/x",
        "/",
        "/?file=a",
        "./x",
        "../y",
        "?x=1",
        "#top",
        "a/b",
        "index.html",
        "/a%20b",
    ] {
        assert!(same_origin(link, "https://example.org"), "{link}");
    }
}

#[test]
fn a_link_of_another_host_scheme_or_port_is_not_of_the_page() {
    for link in [
        "https://www.example.org/",
        "https://example.org.evil.example/",
        "https://evil.example/?https://example.org",
        "http://example.org/",
        "https://example.org:8443/",
        "https://example.org:0443/",
        "https://example.org./",
        "https://example.org:99999/",
        "https://example.org:80/",
        "//evil.example/x",
        "/\\evil.example",
        "\\evil.example",
        "//example.org/x",
    ] {
        assert!(!same_origin(link, "https://example.org"), "{link}");
    }
}

#[test]
fn a_host_a_parser_could_read_two_ways_is_not_read_as_the_pages_own() {
    for link in [
        "https://example.org@evil.example/",
        "https://evil.example@example.org/",
        "https://user:pass@example.org/",
        "https://example.org\\@evil.example/",
        "https://example.org\\.evil.example/",
        "https://example%2eorg/",
        "https://exa\tmple.org/",
        " https://example.org/",
        "https://example.org /",
    ] {
        assert!(!same_origin(link, "https://example.org"), "{link}");
    }
}

#[test]
fn what_has_no_scheme_of_the_web_or_is_no_link_is_not_of_the_page() {
    for link in [
        "javascript:alert(1)",
        "data:text/html,x",
        "mailto:a@example.org",
        "blob:https://example.org/x",
        "file:///etc/passwd",
        "https:example.org",
        "https:/example.org",
        "https:///example.org",
        "ftp://example.org/",
        "",
        "not a link",
        "https://exa\u{202e}mple.org/",
    ] {
        assert!(!same_origin(link, "https://example.org"), "{link}");
    }
}

#[test]
fn a_page_on_an_address_and_a_port_compares_them_as_a_browser_does() {
    let dev = "http://127.0.0.1:8080";
    for link in [
        "http://127.0.0.1:8080/x",
        "http://127.0.0.1:8080",
        "HTTP://127.0.0.1:8080/",
        "/?live=1",
    ] {
        assert!(same_origin(link, dev), "{link}");
    }
    for link in [
        "https://127.0.0.1:8080/",
        "http://127.0.0.1:8081/",
        "http://127.0.0.1/",
        "http://127.0.0.1:08080/",
        "http://localhost:8080/",
        "http://127.0.0.2:8080/",
    ] {
        assert!(!same_origin(link, dev), "{link}");
    }
    // The scheme's own port is the origin written with it or without it.
    assert!(same_origin("http://127.0.0.1:80/x", "http://127.0.0.1"));
    assert!(same_origin("http://127.0.0.1/x", "http://127.0.0.1:80"));
    assert!(same_origin(
        "https://example.org:443/x",
        "https://example.org:443"
    ));
    assert!(!same_origin("https://127.0.0.1:80/x", "http://127.0.0.1"));
}

#[test]
fn an_address_in_brackets_is_one_host_and_its_port_follows_the_bracket() {
    let page = "http://[::1]:8080";
    assert!(same_origin("http://[::1]:8080/x", page));
    assert!(same_origin("http://[::1]/x", "http://[::1]:80"));
    assert!(same_origin(
        "http://[0:0:0:0:0:0:0:1]:8080/x",
        "http://[0:0:0:0:0:0:0:1]:8080"
    ));
    for link in [
        "http://[::1]:8081/x",
        "http://[::1]8080/x",
        "http://[::1]@evil.example/x",
        "http://[::1]evil.example/x",
        "http://[::1]x/x",
        "http://::1:8080/x",
    ] {
        assert!(!same_origin(link, page), "{link}");
    }
    assert!(
        same_origin("/x", page),
        "a reference is of it like of any page"
    );
}

#[test]
fn a_page_with_no_origin_has_no_link_of_its_own() {
    for origin in [
        "null",
        "",
        "file://",
        "https://example.org/",
        "https://example.org/x",
        "https://user@example.org",
        "https://example.org:99999",
        "HTTPS://example.org:0443",
    ] {
        assert!(!same_origin("/x", origin), "{origin:?}");
        assert!(!same_origin("https://example.org/x", origin), "{origin:?}");
    }
    assert!(same_origin("/x", "https://example.org"));
    assert!(same_origin(
        "https://example.org/x",
        "https://example.org:443"
    ));
}
