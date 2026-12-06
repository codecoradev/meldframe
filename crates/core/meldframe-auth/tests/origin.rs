//! The `Origin` rule of ADR-0022 (slice 4): a request that authenticates by cookie, and is not a GET or a HEAD or
//! is a WebSocket upgrade, must carry an `Origin` that is the configured public origin, byte for byte, or carry no
//! `Origin` and say `Sec-Fetch-Site: same-origin`. Anything else is refused.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{
    LOGIN_COOKIE, LOGIN_COOKIE_PLAIN, OriginError, PublicOrigin, SESSION_COOKIE,
    SESSION_COOKIE_PLAIN, origin_ok, origin_required,
};

const APP: &str = "https://app.example.com";

fn public(text: &str) -> PublicOrigin {
    PublicOrigin::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// `origin` and `fetch_site` are the values of the headers of that name, one for each header line.
fn ok(public: &PublicOrigin, origin: &[&str], fetch_site: &[&str]) -> bool {
    origin_ok(
        public,
        origin.iter().map(|v| v.as_bytes()),
        fetch_site.iter().map(|v| v.as_bytes()),
    )
}

#[test]
fn a_public_origin_is_one_canonical_origin_and_nothing_else() {
    for good in [
        "https://app.example.com",
        "https://app.example.com:8443",
        "https://meldframe",
        "https://localhost",
        "https://a-b.example.com",
        "https://a.0x7g",
        "https://0x7f.example.com",
        "https://xn--e1afmkfd.example",
        "http://localhost",
        "http://localhost:5173",
        "http://127.0.0.1",
        "http://127.0.0.1:8080",
        "http://[::1]",
        "http://[::1]:8080",
    ] {
        let p = public(good);
        assert_eq!(p.as_str(), good);
    }
    let label63 = "a".repeat(63);
    let label64 = "a".repeat(64);
    let long = format!(
        "https://{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(61)
    );
    assert!(PublicOrigin::parse(&format!("https://{label63}.example")).is_ok());
    assert!(PublicOrigin::parse(&long).is_ok(), "253 bytes of host");
    for (bad, why) in [
        ("", "empty"),
        ("null", "null"),
        ("https://", "no host"),
        ("https:///", "no host"),
        ("https://app.example.com/", "a trailing slash is a path"),
        ("https://app.example.com/x", "a path"),
        ("https://app.example.com?x=1", "a query"),
        ("https://app.example.com#x", "a fragment"),
        ("https://App.example.com", "upper case host"),
        ("HTTPS://app.example.com", "upper case scheme"),
        ("Https://app.example.com", "mixed case scheme"),
        ("https://app.example.com.", "a trailing dot"),
        ("https://.app.example.com", "a leading dot"),
        ("https://app..example.com", "an empty label"),
        ("https://-app.example.com", "a label starting with a hyphen"),
        ("https://app-.example.com", "a label ending with a hyphen"),
        ("https://app_x.example.com", "an underscore"),
        ("https://user@app.example.com", "a name"),
        ("https://user:pw@app.example.com", "a name and a password"),
        (
            "https://app.example.com@evil.example",
            "a name that looks like a host",
        ),
        (
            "https://app.example.com:443",
            "the default port is never written",
        ),
        ("http://localhost:80", "the default port is never written"),
        ("https://app.example.com:0", "port 0"),
        ("https://app.example.com:65536", "port out of range"),
        ("https://app.example.com:99999999999", "port out of range"),
        (
            "https://app.example.com:08443",
            "a port with a leading zero",
        ),
        ("https://app.example.com:+8443", "a port with a sign"),
        ("https://app.example.com:", "an empty port"),
        ("https://app.example.com:80a", "a port that is not a number"),
        ("https://app.example.com:8443:1", "two ports"),
        ("http://app.example.com", "plain http off loopback"),
        ("http://192.168.1.2", "plain http to an address"),
        ("http://localhost.", "a trailing dot"),
        ("http://LOCALHOST", "upper case host"),
        ("http://127.0.0.2", "loopback but not the one name"),
        ("http://[::2]", "an IPv6 address that is not loopback"),
        ("http://[::1", "an unclosed bracket"),
        ("https://[::1]", "an address over https"),
        ("https://203.0.113.9", "an IPv4 address over https"),
        ("https://0x7f.1", "a number host"),
        ("https://2130706433", "a number host"),
        ("https://1.2.3.4", "a dotted IPv4 address"),
        ("https://0x7f000001", "an IPv4 address in hexadecimal"),
        (
            "https://127.0.0.0x1",
            "a hexadecimal last label: read as IPv4",
        ),
        ("https://0x1.0x2", "hexadecimal labels: read as IPv4"),
        ("https://a.0x7f", "a hexadecimal last label"),
        ("https://a.0x", "an empty hexadecimal last label"),
        ("https://0177.0.0.1", "octal labels"),
        ("https://exa mple.com", "a space"),
        ("https://\u{e9}.example", "a non ASCII host"),
        ("https://app.example.com\u{200b}", "a hidden character"),
        ("https://app.example.com\n", "a line break"),
        ("https://app.example.com\\", "a backslash"),
        (" https://app.example.com", "a leading space"),
        ("https://app.example.com ", "a trailing space"),
        ("ftp://app.example.com", "another scheme"),
        ("wss://app.example.com", "another scheme"),
        ("//app.example.com", "no scheme"),
        ("app.example.com", "no scheme"),
        ("https:app.example.com", "no slashes"),
        (label64.as_str(), "no scheme"),
    ] {
        assert!(PublicOrigin::parse(bad).is_err(), "{bad:?}: {why}");
    }
    assert!(
        PublicOrigin::parse(&format!("https://{label64}.example")).is_err(),
        "a label of 64"
    );
    assert!(
        PublicOrigin::parse(&format!("{long}x")).is_err(),
        "a host of 254 bytes"
    );
    let _: OriginError = PublicOrigin::parse("").unwrap_err();
}

/// The cookie is named by the origin: `__Host-` where the page is on https, which a browser then refuses to let a
/// plain or a sibling site set, and the plain name only where the page is plain http on a loopback name.
#[test]
fn the_session_cookie_name_follows_the_scheme() {
    assert_eq!(public(APP).session_cookie(), SESSION_COOKIE);
    assert_eq!(
        public("https://app.example.com:8443").session_cookie(),
        SESSION_COOKIE
    );
    assert_eq!(public("https://localhost").session_cookie(), SESSION_COOKIE);
    for dev in [
        "http://localhost:5173",
        "http://127.0.0.1:8080",
        "http://[::1]:8080",
    ] {
        assert_eq!(public(dev).session_cookie(), SESSION_COOKIE_PLAIN, "{dev}");
    }
}

/// The login cookie follows the same rule as the session cookie, and says whether it may be `Secure`.
#[test]
fn the_login_cookie_name_and_the_secure_flag_follow_the_scheme() {
    assert_eq!(public(APP).login_cookie(), LOGIN_COOKIE);
    assert!(public(APP).is_secure());
    for dev in ["http://localhost:5173", "http://127.0.0.1:8080"] {
        assert_eq!(public(dev).login_cookie(), LOGIN_COOKIE_PLAIN, "{dev}");
        assert!(!public(dev).is_secure(), "{dev}");
    }
    assert_ne!(LOGIN_COOKIE, SESSION_COOKIE);
    assert_ne!(LOGIN_COOKIE_PLAIN, SESSION_COOKIE_PLAIN);
}

#[test]
fn the_error_says_what_is_wrong_and_not_the_text() {
    let secret = "https://user:hunter2@app.example.com";
    let shown = format!(
        "{} {:?}",
        PublicOrigin::parse(secret).unwrap_err(),
        PublicOrigin::parse(secret).unwrap_err()
    );
    assert!(!shown.contains("hunter2"), "{shown}");
}

/// The table of ADR-0022: the Origin of the page is the origin, and no other Origin is.
#[test]
fn only_the_configured_origin_is_accepted_as_the_origin() {
    let p = public(APP);
    assert!(ok(&p, &[APP], &[]), "the page itself");
    assert!(ok(&p, &[APP], &["same-origin"]));
    for (origin, why) in [
        ("https://evil.example", "another site"),
        ("https://app.example.com.evil.example", "a longer host"),
        (
            "https://evil.example/https://app.example.com",
            "ours inside a path",
        ),
        (
            "https://app.example.com@evil.example",
            "a name that looks like ours",
        ),
        (
            "https://evil.example@app.example.com",
            "userinfo before our host",
        ),
        ("https://user:pw@app.example.com", "userinfo"),
        ("http://app.example.com", "another scheme"),
        ("https://app.example.com:8443", "another port"),
        ("https://app.example.com:443", "the default port written"),
        ("https://APP.example.com", "host case"),
        ("https://App.Example.Com", "host case"),
        ("HTTPS://app.example.com", "scheme case"),
        ("https://app.example.com.", "a trailing dot"),
        ("https://app.example.com/", "a trailing slash"),
        ("https://app.example.com/x", "a path"),
        ("https://app.example.com?", "a query"),
        ("https://sub.app.example.com", "a subdomain"),
        ("https://example.com", "a parent domain"),
        ("null", "the opaque origin of a sandbox or a redirect"),
        ("NULL", "the opaque origin, in capitals"),
        ("", "empty"),
        (" ", "blank"),
        (" https://app.example.com", "a leading space"),
        ("https://app.example.com ", "a trailing space"),
        ("https://app.example.com\0", "a NUL"),
        ("https://app.example.com\u{200b}", "a hidden character"),
        (
            "https://app.example.co\u{200d}m",
            "a hidden character inside",
        ),
        ("*", "a wildcard"),
        ("file://", "file"),
    ] {
        assert!(!ok(&p, &[origin], &[]), "{origin:?}: {why}");
        // The Origin that is there decides: a Sec-Fetch-Site that says the same origin cannot rescue it.
        assert!(
            !ok(&p, &[origin], &["same-origin"]),
            "{origin:?} with same-origin: {why}"
        );
    }
    let with_port = public("https://app.example.com:8443");
    assert!(ok(&with_port, &["https://app.example.com:8443"], &[]));
    assert!(!ok(&with_port, &[APP], &[]), "no port is not the port");
    let dev = public("http://localhost:5173");
    assert!(ok(&dev, &["http://localhost:5173"], &[]));
    assert!(
        !ok(&dev, &["http://127.0.0.1:5173"], &[]),
        "another name of the same host"
    );
    assert!(
        !ok(&dev, &["http://localhost:5174"], &[]),
        "another dev server on the host"
    );
    assert!(!ok(&dev, &["https://localhost:5173"], &[]));
}

#[test]
fn an_origin_that_is_not_text_is_refused() {
    let p = public(APP);
    for bytes in [
        &b"\xff"[..],
        b"https://app.example.com\xff",
        b"\xc3\x28",
        b"https://app.example.com\r\n",
    ] {
        assert!(!origin_ok(&p, [bytes], std::iter::empty()), "{bytes:?}");
    }
}

/// An Origin header that is repeated is refused, though every copy is the good one: two proxies that read it
/// differently are an opening, and a browser sends one.
#[test]
fn more_than_one_origin_header_is_refused() {
    let p = public(APP);
    for origin in [
        [APP, APP],
        [APP, "https://evil.example"],
        ["https://evil.example", APP],
    ] {
        assert!(!ok(&p, &origin, &[]), "{origin:?}");
        assert!(!ok(&p, &origin, &["same-origin"]), "{origin:?}");
    }
    assert!(!ok(&p, &[APP, APP, APP], &[]));
}

/// With no Origin the fetch metadata decides: one `Sec-Fetch-Site` header that says `same-origin`, as written.
#[test]
fn without_an_origin_only_same_origin_fetch_metadata_is_accepted() {
    let p = public(APP);
    assert!(ok(&p, &[], &["same-origin"]));
    for (site, why) in [
        (vec![], "no metadata (a script or an old browser)"),
        (vec!["cross-site"], "another site"),
        (vec!["same-site"], "a sibling site"),
        (vec!["none"], "typed in the address bar"),
        (vec![""], "empty"),
        (vec![" same-origin"], "padded"),
        (vec!["same-origin "], "padded"),
        (vec!["Same-Origin"], "case"),
        (vec!["SAME-ORIGIN"], "case"),
        (vec!["same-origin, cross-site"], "a list"),
        (vec!["same-origin;x"], "a parameter"),
        (vec!["same-origin", "same-origin"], "a repeated header"),
        (
            vec!["same-origin", "cross-site"],
            "a repeated header that disagrees",
        ),
        (
            vec!["cross-site", "same-origin"],
            "a repeated header that disagrees",
        ),
        (vec!["samesite"], "unknown"),
    ] {
        assert!(!ok(&p, &[], &site), "{site:?}: {why}");
    }
    assert!(!origin_ok(
        &p,
        std::iter::empty(),
        [&b"same-origin\xff"[..]]
    ));
    assert!(!origin_ok(&p, std::iter::empty(), [&b"\xff"[..]]));
}

/// A check on the method and the upgrade: every method but GET and HEAD, as written, and every upgrade.
#[test]
fn the_check_is_for_unsafe_methods_and_for_upgrades() {
    for method in ["GET", "HEAD"] {
        assert!(!origin_required(method, false), "{method}");
        assert!(
            origin_required(method, true),
            "{method} that asks to upgrade"
        );
    }
    for method in [
        "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "CONNECT", "TRACE", "get", "head", "Get",
        "GET ", "", "PROPFIND", "MFGET",
    ] {
        assert!(origin_required(method, false), "{method:?}");
        assert!(
            origin_required(method, true),
            "{method:?} that asks to upgrade"
        );
    }
}
