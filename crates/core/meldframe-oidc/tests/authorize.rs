//! The authorization request (ADR-0022, slice 5b): the URL the browser is sent to. Every parameter is percent-encoded
//! on its own, so no value can add a parameter of its own, and the two addresses (the provider's and our own callback)
//! are https, or http only on loopback, with nothing in them that a browser or a proxy could read another way.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::login::*;
use meldframe_oidc::{AuthorizeError as E, AuthorizeRequest, authorize_url};

const SCOPE: &[&str] = &["openid", "profile"];

fn request<'a>() -> AuthorizeRequest<'a> {
    AuthorizeRequest {
        endpoint: AUTHORIZE,
        client_id: CLIENT,
        redirect_uri: REDIRECT,
        scope: SCOPE,
    }
}

fn url(r: &AuthorizeRequest<'_>) -> Result<String, E> {
    authorize_url(r, &attempt())
}

/// The query as a list of (name, still-encoded value), split the way a server splits it.
fn query(url: &str) -> Vec<(&str, &str)> {
    let (_, q) = url.split_once('?').expect("a query");
    q.split('&')
        .map(|p| p.split_once('=').expect("name=value"))
        .collect()
}

fn count(url: &str, name: &str) -> usize {
    query(url).iter().filter(|(n, _)| *n == name).count()
}

#[test]
fn the_url_is_exactly_this() {
    assert_eq!(
        url(&request()).unwrap(),
        format!(
            "{AUTHORIZE}?response_type=code&client_id={CLIENT}\
             &redirect_uri=https%3A%2F%2Fmeldframe.example%2Fv1%2Fauth%2Fcallback\
             &scope=openid%20profile&state={STATE}&nonce={NONCE}\
             &code_challenge={CHALLENGE}&code_challenge_method=S256"
        )
    );
}

#[test]
fn each_parameter_is_there_once_and_the_challenge_is_s256_never_plain() {
    let u = url(&request()).unwrap();
    for name in [
        "response_type",
        "client_id",
        "redirect_uri",
        "scope",
        "state",
        "nonce",
        "code_challenge",
        "code_challenge_method",
    ] {
        assert_eq!(count(&u, name), 1, "{name}");
    }
    assert_eq!(query(&u).len(), 8);
    assert!(!u.contains("plain") && !u.contains(VERIFIER));
    assert!(!u.contains('#') && !u.contains(' ') && u.is_ascii());
}

#[test]
fn the_state_the_nonce_and_the_challenge_are_the_attempts() {
    let a = attempt();
    let u = authorize_url(&request(), &a).unwrap();
    let get = |n| {
        query(&u)
            .into_iter()
            .find(|(k, _)| *k == n)
            .unwrap()
            .1
            .to_owned()
    };
    assert_eq!(
        (get("state"), get("nonce")),
        (a.state().into(), a.nonce().into())
    );
    assert_eq!(get("code_challenge"), a.challenge());
    // A second attempt makes a second URL.
    let mut other = entropy();
    other[7] ^= 0x55;
    let b = meldframe_oidc::Attempt::begin(&other, T0).unwrap();
    assert_ne!(authorize_url(&request(), &b).unwrap(), u);
}

#[test]
fn a_value_cannot_add_a_parameter_of_its_own() {
    // `&`, `=`, `%`, `/`, `:` and `@` are legal in a client id; they leave as percent-escapes, so one `scope` stays one.
    let mut r = request();
    r.client_id = "a&scope=admin&b=c%d~e.f-g_h/i:j@k";
    let u = url(&r).unwrap();
    assert!(
        u.contains("client_id=a%26scope%3Dadmin%26b%3Dc%25d~e.f-g_h%2Fi%3Aj%40k&"),
        "{u}"
    );
    assert_eq!(count(&u, "scope"), 1);
    assert_eq!(query(&u).len(), 8);
}

#[test]
fn a_client_id_is_visible_ascii_of_a_sane_length() {
    let long = "a".repeat(2049);
    let max = "a".repeat(2048);
    for bad in [
        "",
        " ",
        "a b",
        "a\n",
        "a\0",
        "a\t",
        "é",
        "a\u{202e}",
        "a\u{7f}",
        "\u{200b}",
        &long,
    ] {
        let mut r = request();
        r.client_id = bad;
        assert_eq!(url(&r), Err(E::BadClientId), "{bad:?}");
    }
    let mut r = request();
    r.client_id = &max;
    assert!(url(&r).is_ok());
}

#[test]
fn the_scope_is_a_list_of_plain_words_that_has_openid() {
    let injected: [&[&str]; 14] = [
        &["openid", "profile&prompt=none"],
        &["openid&prompt=none"],
        &["openid prompt=none"],
        &["openid", "a=b"],
        &["openid", "x%20y"],
        &["openid", "a+b"],
        &["openid", "a#b"],
        &["openid", "a\nb"],
        &["openid", ""],
        &["openid", "\"quoted\""],
        &["openid", "back\\slash"],
        &["openid", "é"],
        &["openid", "a,b"],
        &["openid", "a;b"],
    ];
    for scope in injected {
        let mut r = request();
        r.scope = scope;
        assert_eq!(url(&r), Err(E::BadScope), "{scope:?}");
    }
    let wide = "a".repeat(512);
    let mut r = request();
    let words = ["openid", wide.as_str()];
    r.scope = &words;
    assert_eq!(url(&r), Err(E::BadScope), "513 bytes with the separator");
    let many: Vec<String> = (0..17).map(|i| format!("s{i}")).collect();
    let mut many: Vec<&str> = many.iter().map(String::as_str).collect();
    many.insert(0, "openid");
    let (empty, no_openid, twice, openid_case): (&[&str], &[&str], &[&str], &[&str]) =
        (&[], &["profile"], &["openid", "openid"], &["OpenID"]);
    for scope in [empty, no_openid, twice, openid_case, &many[..]] {
        let mut r = request();
        r.scope = scope;
        assert_eq!(url(&r), Err(E::BadScope), "{scope:?}");
    }
    // Words of a provider's own, with the characters of a URN or a URL, are fine and are escaped.
    let mut r = request();
    r.scope = &["openid", "api://x/read.all", "urn:a:b", "a-b_c.d"];
    let u = url(&r).unwrap();
    assert!(
        u.contains("scope=openid%20api%3A%2F%2Fx%2Fread.all%20urn%3Aa%3Ab%20a-b_c.d&"),
        "{u}"
    );
    let mut r = request();
    r.scope = &["profile", "openid"];
    assert!(url(&r).unwrap().contains("scope=profile%20openid&"));
}

const GOOD: &[&str] = &[
    "https://gatehouse.example/oauth/authorize",
    "https://gatehouse.example/",
    "https://gatehouse.example",
    "https://gatehouse.example:8443/a/b-c_d.e~f",
    "https://a.b.c.example/x",
    "https://xn--bcher-kva.example/x",
    "http://localhost/x",
    "http://localhost:5173/v1/auth/callback",
    "http://127.0.0.1:8080/v1/auth/callback",
    "http://[::1]:8080/v1/auth/callback",
    "https://gatehouse.example:1/x",
    "https://gatehouse.example:65535/x",
    "https://gatehouse.example.0x7g/x",
    "https://a.b/",
    "https://1.example/x",
    "https://gatehouse.example.x1/x",
];

/// A name of `len` bytes made of three labels of 63 bytes and one of whatever is left (never all digits).
fn host_of(len: usize) -> String {
    let full = format!("{0}.{0}.{0}.", "a".repeat(63));
    let rest = "b".repeat(len - full.len());
    assert!(rest.len() <= 63);
    format!("{full}{rest}")
}

fn refused() -> Vec<String> {
    let mut v: Vec<String> = [
        "",
        "https://",
        "https:///x",
        "//gatehouse.example/x",
        "gatehouse.example/x",
        "/x",
        "HTTPS://gatehouse.example/x",
        "Https://gatehouse.example/x",
        " https://gatehouse.example/x",
        "https://gatehouse.example/x ",
        "https://Gatehouse.example/x",
        "https://GATEHOUSE.EXAMPLE/x",
        "https://gatehouse.example/x y",
        "ftp://gatehouse.example/x",
        "javascript:alert(1)",
        "data:text/html,x",
        "file:///etc/passwd",
        "https:gatehouse.example/x",
        "https:/gatehouse.example/x",
        "https:\\\\gatehouse.example\\x",
        "https://gatehouse.example\\x",
        "https://gatehouse.example/a\\b",
        // Not https, and not loopback.
        "http://gatehouse.example/x",
        "http://localhost.evil.example/x",
        "http://127.0.0.1.evil.example/x",
        "http://127.0.0.2/x",
        "http://0.0.0.0/x",
        "http://[::2]/x",
        "http://[::1/x",
        "http://LOCALHOST/x",
        "http://127.1/x",
        "http://2130706433/x",
        // A name and password in front of the host, or a host that is another one.
        "https://user@gatehouse.example/x",
        "https://user:pw@gatehouse.example/x",
        "https://@gatehouse.example/x",
        "https://gatehouse.example@evil.example/x",
        "https://gatehouse.example:443@evil.example/x",
        "http://localhost@evil.example/x",
        "http://localhost:80@evil.example/x",
        // A fragment, a query, an escape.
        "https://gatehouse.example/x#f",
        "https://gatehouse.example/x#",
        "https://gatehouse.example#f",
        "https://gatehouse.example/x?a=b",
        "https://gatehouse.example/x?",
        "https://gatehouse.example?",
        "https://gatehouse.example/%2e%2e/x",
        "https://gatehouse.example/x%2fy",
        "https://gatehouse.example/%",
        "https://gatehouse%2eexample/x",
        // A port that is not one.
        "https://gatehouse.example:/x",
        "https://gatehouse.example:0/x",
        "https://gatehouse.example:65536/x",
        "https://gatehouse.example:99999999999999999999/x",
        "https://gatehouse.example:80a/x",
        "https://gatehouse.example:-1/x",
        "https://gatehouse.example:+1/x",
        "https://gatehouse.example:443:443/x",
        // A host that is not a plain name.
        "https://gatehouse_example/x",
        "https://.gatehouse.example/x",
        "https://gatehouse.example./x",
        "https://gatehouse..example/x",
        "https://-gatehouse.example/x",
        "https://gatehouse-.example/x",
        "https://gatehouse.example-/x",
        "https://gate house.example/x",
        "https://gatehouse.exämple/x",
        "https://gatehouse.example\u{202e}/x",
        "https://gatehouse\u{200b}.example/x",
        "https://\u{ff47}atehouse.example/x",
        "https://[::1]/x",
        // A host with no dot, or whose last label is a number: an IP address in some spelling, or a bare name.
        "https://127.0.0.1/",
        "https://127.0.0.1:8443/x",
        "https://10.0.0.1/x",
        "https://2130706433/",
        "https://0x7f.1/",
        "https://0x7f.0x1/",
        "https://0x7f000001/",
        "https://0x/",
        "https://a.0x/",
        "https://017700000001/",
        "https://gatehouse.example.123/x",
        "https://idp/",
        "https://localhost/x",
        "https://x/:0080",
        "https://x/",
        // A port written with a leading zero, or with a plus.
        "https://gatehouse.example:0080/x",
        "https://gatehouse.example:08/x",
        "https://gatehouse.example:00/x",
        "http://localhost:0080/x",
        "http://127.0.0.1:05173/x",
        "https://127.0.0.1:8080/x\u{0}",
        // Paths that are not a plain path.
        "https://gatehouse.example/./x",
        "https://gatehouse.example/../x",
        "https://gatehouse.example/x/..",
        "https://gatehouse.example/x/.",
        "https://gatehouse.example//x",
        "https://gatehouse.example/x//y",
        "https://gatehouse.example/a b",
        "https://gatehouse.example/a\tb",
        "https://gatehouse.example/a\nb",
        "https://gatehouse.example/a\rb",
        "https://gatehouse.example/a;b",
        "https://gatehouse.example/a,b",
        "https://gatehouse.example/a@b",
        "https://gatehouse.example/a&b",
        "https://gatehouse.example/a=b",
        "https://gatehouse.example/é",
        "https://gatehouse.example/\u{202e}",
        "https://gatehouse.example/\u{7f}",
        "https://gatehouse.example/\"",
        "https://gatehouse.example/<",
    ]
    .map(String::from)
    .to_vec();
    v.push(format!("https://gatehouse.example/{}", "a".repeat(2048)));
    // A label of 64 bytes, and a host of 254.
    v.push(format!("https://{}.example/x", "a".repeat(64)));
    v.push(format!("https://example.{}/x", "a".repeat(64)));
    v.push(format!("https://{}/x", host_of(254)));
    v
}

#[test]
fn the_good_addresses_are_taken_for_both_the_provider_and_the_callback() {
    for good in GOOD {
        let mut r = request();
        r.endpoint = good;
        let u = url(&r).unwrap_or_else(|e| panic!("{good}: {e}"));
        assert!(u.starts_with(&format!("{good}?response_type=code&")), "{u}");
        let mut r = request();
        r.redirect_uri = good;
        let u = url(&r).unwrap_or_else(|e| panic!("{good}: {e}"));
        assert_eq!(count(&u, "redirect_uri"), 1);
    }
    // The longest label (63 bytes) and the longest host (253 bytes).
    let label63 = format!("https://{}.example/x", "a".repeat(63));
    let host253 = format!("https://{}/x", host_of(253));
    for edge in [&label63, &host253] {
        let mut r = request();
        r.endpoint = edge;
        assert!(url(&r).is_ok(), "{edge}");
    }
    // The longest address: 2,048 bytes.
    let pad = "a".repeat(2048 - "https://gatehouse.example/".len());
    let edge = format!("https://gatehouse.example/{pad}");
    assert_eq!(edge.len(), 2048);
    let mut r = request();
    r.endpoint = &edge;
    assert!(url(&r).is_ok());
}

#[test]
fn a_provider_address_that_is_not_plain_https_is_refused() {
    for bad in refused() {
        let mut r = request();
        r.endpoint = &bad;
        assert_eq!(url(&r), Err(E::BadEndpoint), "{bad:?}");
    }
}

#[test]
fn a_callback_address_that_is_not_plain_https_is_refused() {
    for bad in refused() {
        let mut r = request();
        r.redirect_uri = &bad;
        assert_eq!(url(&r), Err(E::BadRedirectUri), "{bad:?}");
    }
}

#[test]
fn the_codes_are_stable_and_say_nothing_of_the_input() {
    for (e, code) in [
        (E::BadEndpoint, "authorize_endpoint_invalid"),
        (E::BadRedirectUri, "authorize_redirect_uri_invalid"),
        (E::BadClientId, "authorize_client_id_invalid"),
        (E::BadScope, "authorize_scope_invalid"),
    ] {
        assert_eq!((e.code(), e.to_string().as_str()), (code, code));
    }
}
