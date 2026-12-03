//! The one reader of a host name and a port: what an origin or an address may be spelled as.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_text::{dns_name, port_number};

#[test]
fn a_name_is_lower_case_labels_and_the_last_is_not_a_number() {
    for good in [
        "example.com",
        "a-b.example.com",
        "xn--e1afmkfd.example",
        "0x7f.example.com",
        "a.0x7g",
        "1.2.3.4a",
    ] {
        assert!(dns_name(good, 2), "{good}");
    }
    let l63 = "a".repeat(63);
    assert!(dns_name(&format!("{l63}.example"), 2));
    assert!(!dns_name(&format!("{}.example", "a".repeat(64)), 2));
    let host253 = format!("{l63}.{l63}.{l63}.{}", "d".repeat(61));
    assert_eq!(host253.len(), 253);
    assert!(dns_name(&host253, 2));
    assert!(!dns_name(&format!("{host253}d"), 2));
    for (bad, why) in [
        ("", "empty"),
        (".", "empty labels"),
        ("a..b", "an empty label"),
        ("a.b.", "a trailing dot"),
        (".a.b", "a leading dot"),
        ("-a.b", "a hyphen first"),
        ("a-.b", "a hyphen last"),
        ("A.b", "upper case"),
        ("a_b.c", "an underscore"),
        ("a b.c", "a space"),
        ("\u{e9}.c", "not ASCII"),
        ("1.2.3.4", "dotted IPv4"),
        ("127.1", "short IPv4"),
        ("2130706433", "IPv4 as one number"),
        ("0177.0.0.1", "octal IPv4"),
        ("0x7f000001.x.1", "a number last label"),
        ("127.0.0.0x1", "hex last label"),
        ("0x1.0x2", "hex last label"),
        ("a.0x7f", "hex last label"),
        ("a.0x", "0x alone is zero"),
        ("a.0xABC", "upper case hex"),
    ] {
        assert!(!dns_name(bad, 2), "{bad}: {why}");
    }
}

#[test]
fn the_least_number_of_labels_is_the_callers() {
    assert!(dns_name("localhost", 1));
    assert!(dns_name("idp", 1), "any single label, not only localhost");
    assert!(!dns_name("idp", 2));
    assert!(!dns_name("localhost", 2));
    assert!(dns_name("a.b", 2));
    assert!(!dns_name("a.b", 3));
    assert!(
        !dns_name("0x7f", 1),
        "a number is no name with one label either"
    );
    assert!(!dns_name("12", 1));
}

#[test]
fn a_port_is_plain_digits_in_range_and_not_the_one_left_out() {
    for good in ["1", "80", "8443", "65535"] {
        assert!(port_number(good, None), "{good}");
    }
    assert!(!port_number("80", Some(80)));
    assert!(port_number("81", Some(80)));
    for bad in [
        "", "0", "08", "00080", "65536", "99999", "123456", "+80", "-1", "8a", " 80", "８０",
    ] {
        assert!(!port_number(bad, None), "{bad:?}");
    }
}
