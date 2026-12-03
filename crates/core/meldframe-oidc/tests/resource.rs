//! The resource identifier (ADR-0022, slice 6): the one address an access token must be made for, held to the same
//! plain shape as the addresses of the login flow, and written without a trailing slash.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_oidc::{Resource, ResourceError as E};

#[test]
fn a_plain_address_without_a_trailing_slash_is_a_resource() {
    for good in [
        "https://meldframe.example/mcp",
        "https://meldframe.example",
        "https://app.meldframe.example:8443/mcp",
        "https://meldframe.example/a/b/mcp",
        "http://localhost:8080/mcp",
        "http://127.0.0.1:8080/mcp",
        "http://[::1]:8080/mcp",
    ] {
        let r = Resource::new(good).unwrap();
        assert_eq!(r.as_str(), good);
    }
}

#[test]
fn an_address_that_is_not_plain_is_refused() {
    let long = format!("https://meldframe.example/{}", "a".repeat(2048));
    for bad in [
        "",
        "meldframe.example/mcp",
        "//meldframe.example/mcp",
        "ftp://meldframe.example/mcp",
        "http://meldframe.example/mcp",
        "https://meldframe/mcp",
        "https://127.0.0.1/mcp",
        "https://2130706433/mcp",
        "https://MELDFRAME.example/mcp",
        "https://user:pw@meldframe.example/mcp",
        "https://meldframe.example/mcp?x=1",
        "https://meldframe.example/mcp#frag",
        "https://meldframe.example/mcp%2f",
        "https://meldframe.example/../mcp",
        "https://meldframe.example//mcp",
        "https://meldframe.example\\mcp",
        "https://meldframe.example/m cp",
        "https://meldframe.example/mcp\r\nSet-Cookie: a=b",
        "https://meldframe.example/mcp\"",
        "https://meldframe.example/mcp\u{200b}",
        "https://meldframe.example/mcp ",
        " https://meldframe.example/mcp",
        "https://meldframe.example:0/mcp",
        "https://meldframe.example:99999/mcp",
        "https://meldframe.ex\u{e4}mple/mcp",
        &long,
    ] {
        assert_eq!(Resource::new(bad).unwrap_err(), E::BadAddress, "{bad:?}");
    }
}

#[test]
fn a_trailing_slash_is_a_different_resource_and_is_refused() {
    for bad in [
        "https://meldframe.example/",
        "https://meldframe.example/mcp/",
        "https://meldframe.example/a/b/",
    ] {
        assert_eq!(Resource::new(bad).unwrap_err(), E::TrailingSlash, "{bad}");
    }
}

#[test]
fn a_refusal_has_a_stable_code_that_is_its_text() {
    for (e, code) in [
        (E::BadAddress, "resource_invalid"),
        (E::TrailingSlash, "resource_trailing_slash"),
    ] {
        assert_eq!((e.code(), e.to_string()), (code, code.to_owned()));
    }
}
