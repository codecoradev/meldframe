//! The app's link rule at its seam (`meldframe_app::link_rule::may_open`): a link from text that came from a model is never
//! opened, one of the page's own origin is gone to in the page, one of another origin opens in a tab from a person's text alone,
//! and what is not an address that may be opened is refused with the reason of the link rule.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app::link_rule::{LinkSource, Opening, Refusal, may_open};
use meldframe_text::LinkRefused;

const PAGE: &str = "https://example.org";
const DEV: &str = "http://127.0.0.1:8080";

#[test]
fn a_link_from_a_model_is_never_opened_whatever_it_says() {
    // The page's own, another origin, a hostile address, an empty text: where the text came from decides before it is read.
    for link in [
        "https://example.org/file",
        "/?file=x",
        "https://docs.example.org/",
        "javascript:alert(1)",
        "",
        "not a link",
    ] {
        assert_eq!(
            may_open(link, PAGE, LinkSource::Model),
            Err(Refusal::FromModel),
            "{link:?}"
        );
    }
}

#[test]
fn a_link_of_the_pages_own_origin_is_gone_to_in_the_page() {
    for link in [
        "https://example.org/file",
        "HTTPS://EXAMPLE.ORG:443/a?b=1#c",
        "/",
        "/?file=x",
        "./x",
        "#top",
    ] {
        assert_eq!(
            may_open(link, PAGE, LinkSource::Person),
            Ok(Opening::Navigate),
            "{link}"
        );
    }
    // The development page is plain http on an address and a port: its own links are of its origin the same way.
    for link in ["http://127.0.0.1:8080/?live=1", "/?live=1"] {
        assert_eq!(
            may_open(link, DEV, LinkSource::Person),
            Ok(Opening::Navigate),
            "{link}"
        );
    }
}

#[test]
fn a_link_of_another_origin_opens_in_another_tab_and_only_from_a_person() {
    for link in [
        "https://docs.example.org/",
        "https://docs.example.org/a/b?x=1#y",
    ] {
        assert_eq!(
            may_open(link, PAGE, LinkSource::Person),
            Ok(Opening::NewTab),
            "{link}"
        );
        assert_eq!(
            may_open(link, PAGE, LinkSource::Model),
            Err(Refusal::FromModel),
            "{link}"
        );
    }
}

#[test]
fn an_address_that_may_not_be_opened_is_refused_with_the_reason_of_the_link_rule() {
    let refused = |link: &str, reason| {
        assert_eq!(
            may_open(link, PAGE, LinkSource::Person),
            Err(Refusal::Address(reason)),
            "{link}"
        );
    };
    refused("", LinkRefused::Empty);
    // Not a link: another scheme than https, or a reference with no scheme on a page that has no origin.
    refused("javascript:alert(1)", LinkRefused::Scheme);
    refused("mailto:a@example.org", LinkRefused::Scheme);
    refused("//evil.example/x", LinkRefused::Scheme);
    refused("http://docs.example.org/", LinkRefused::Scheme);
    refused("https:evil.example", LinkRefused::Scheme);
    refused("https://good.example@evil.example/", LinkRefused::Authority);
    refused("https://docs.example.org:8443/", LinkRefused::Authority);
    refused("https://127.0.0.1/", LinkRefused::Host);
    refused("https://x.localhost/", LinkRefused::Host);
    refused("not a link", LinkRefused::NotPlain);
    refused("https://exa\u{202e}mple.org/", LinkRefused::NotPlain);
    refused(
        &format!("https://docs.example.org/{}", "a".repeat(3000)),
        LinkRefused::TooLong,
    );
}

#[test]
fn a_link_that_only_looks_like_the_pages_own_is_not_gone_to_in_the_page() {
    // Each of these carries the page's own host in its text and goes elsewhere in a browser: none is of the page, and none opens.
    for link in [
        "https://example.org@evil.example/",
        "https://example.org.evil.example/",
        "https://example.org\\@evil.example/",
        "/\\evil.example",
        "//example.org.evil.example/x",
        "https://example.org:8443/",
        "http://example.org/",
    ] {
        let answer = may_open(link, PAGE, LinkSource::Person);
        assert_ne!(answer, Ok(Opening::Navigate), "{link}");
        assert_ne!(answer, Ok(Opening::NewTab), "{link}");
    }
}

#[test]
fn a_page_with_no_origin_opens_another_site_in_a_tab_and_no_reference() {
    for origin in ["null", ""] {
        assert_eq!(
            may_open("https://docs.example.org/", origin, LinkSource::Person),
            Ok(Opening::NewTab),
            "{origin:?}"
        );
        assert_eq!(
            may_open("/x", origin, LinkSource::Person),
            Err(Refusal::Address(LinkRefused::Scheme)),
            "{origin:?}"
        );
    }
}
