//! The cookie header rules of ADR-0022 (slice 4): the session cookie is found by its exact name in a header that
//! is well formed all the way through, once, with a value of 1 to 64 cookie octets, and a header that breaks a
//! rule gives no credential at all.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{
    CookieError, MAX_COOKIE_BYTES, MAX_COOKIE_PAIRS, MAX_COOKIE_VALUE, SESSION_COOKIE,
    SESSION_COOKIE_PLAIN, cookie_value,
};

const SID: &str = "k3Jx9mQ0v1ZtY7bN4cD2aE6fG8hI5lOpRsUwXyAz-_c";

fn find<'a>(name: &str, lines: &[&'a str]) -> Result<Option<&'a str>, CookieError> {
    cookie_value(name, lines.iter().map(|l| l.as_bytes()))
}

fn ours<'a>(lines: &[&'a str]) -> Result<Option<&'a str>, CookieError> {
    find(SESSION_COOKIE, lines)
}

#[test]
fn the_names_are_the_ones_of_the_adr() {
    assert_eq!(SESSION_COOKIE, "__Host-mf_sid");
    assert_eq!(SESSION_COOKIE_PLAIN, "mf_sid");
    assert_eq!(MAX_COOKIE_VALUE, 64);
}

#[test]
fn the_session_cookie_is_found_wherever_it_stands() {
    let at_start = format!("{SESSION_COOKIE}={SID}; theme=dark; lang=en");
    let in_middle = format!("theme=dark; {SESSION_COOKIE}={SID}; lang=en");
    let at_end = format!("theme=dark; lang=en; {SESSION_COOKIE}={SID}");
    let alone = format!("{SESSION_COOKIE}={SID}");
    for line in [&at_start, &in_middle, &at_end, &alone] {
        assert_eq!(ours(&[line]), Ok(Some(SID)), "{line}");
    }
}

#[test]
fn no_cookie_and_no_session_cookie_are_no_credential_and_not_an_error() {
    assert_eq!(cookie_value(SESSION_COOKIE, std::iter::empty()), Ok(None));
    assert_eq!(ours(&["theme=dark"]), Ok(None));
    assert_eq!(ours(&["theme=dark; lang=en"]), Ok(None));
    // A cookie whose value is empty is a cookie that is there: for another name it is nothing of ours.
    assert_eq!(ours(&["theme="]), Ok(None));
}

/// The name is matched whole and as written: cookie names are case sensitive, and the plain development name is not
/// the `__Host-` one, so the name that is not asked for is only another cookie.
#[test]
fn only_the_exact_name_is_the_session_cookie() {
    for line in [
        format!("__host-mf_sid={SID}"),
        format!("__HOST-MF_SID={SID}"),
        format!("{SESSION_COOKIE_PLAIN}={SID}"),
        format!("x{SESSION_COOKIE}={SID}"),
        format!("{SESSION_COOKIE}x={SID}"),
        format!("{SESSION_COOKIE}2={SID}"),
        format!("_{SESSION_COOKIE}={SID}"),
        format!("Host-mf_sid={SID}"),
    ] {
        assert_eq!(ours(&[&line]), Ok(None), "{line}");
    }
    let plain = format!("{SESSION_COOKIE_PLAIN}={SID}; {SESSION_COOKIE}x=1");
    assert_eq!(find(SESSION_COOKIE_PLAIN, &[&plain]), Ok(Some(SID)));
    let host = format!("{SESSION_COOKIE}={SID}");
    assert_eq!(find(SESSION_COOKIE_PLAIN, &[&host]), Ok(None));
}

/// A cookie that is repeated is refused, whatever its values, and also across two header lines (HTTP/2 may split
/// a cookie header in several), so a second copy planted by another page cannot be chosen over the first.
#[test]
fn a_repeated_session_cookie_is_refused() {
    let same = format!("{SESSION_COOKIE}={SID}; {SESSION_COOKIE}={SID}");
    let other = format!("{SESSION_COOKIE}={SID}; a=b; {SESSION_COOKIE}=zzz");
    let first = format!("{SESSION_COOKIE}={SID}");
    let second = format!("a=b; {SESSION_COOKIE}=zzz");
    for lines in [
        vec![same.as_str()],
        vec![other.as_str()],
        vec![first.as_str(), second.as_str()],
        vec![first.as_str(), first.as_str()],
    ] {
        assert_eq!(ours(&lines), Err(CookieError::Repeated), "{lines:?}");
    }
    // The same name twice that is not the session cookie is nothing to us, and the session cookie once is fine.
    let dup_other = format!("a=1; a=2; {SESSION_COOKIE}={SID}");
    assert_eq!(ours(&[&dup_other]), Ok(Some(SID)));
}

/// A repeated session cookie whose copy is empty or too long is still refused, as repeated or as a bad value, and
/// never reads as the good one.
#[test]
fn a_repeat_never_lets_the_good_copy_through() {
    let empty = format!("{SESSION_COOKIE}={SID}; {SESSION_COOKIE}=");
    let long = format!(
        "{SESSION_COOKIE}={SID}; {SESSION_COOKIE}={}",
        "a".repeat(65)
    );
    for line in [&empty, &long] {
        assert!(ours(&[line]).is_err(), "{line}");
    }
}

#[test]
fn the_value_is_one_to_64_cookie_octets() {
    let edge = "a".repeat(MAX_COOKIE_VALUE);
    assert_eq!(
        ours(&[&format!("{SESSION_COOKIE}={edge}")]),
        Ok(Some(edge.as_str()))
    );
    let over = "a".repeat(MAX_COOKIE_VALUE + 1);
    for value in [
        "",
        over.as_str(),
        "\"quoted\"",
        "\"\"",
        "a\"b",
        "a,b",
        "a\\b",
    ] {
        let line = format!("{SESSION_COOKIE}={value}");
        assert_eq!(ours(&[&line]), Err(CookieError::BadValue), "{value:?}");
    }
    // Text that is no visible ASCII at all breaks the form of the header and is not a value to judge.
    for value in ["a\u{e9}b", "a\u{7f}b", "a\tb", "a\x01b", "a b", "a;b"] {
        let line = format!("{SESSION_COOKIE}={value}");
        assert_eq!(ours(&[&line]), Err(CookieError::Malformed), "{value:?}");
    }
    // The pair splits at the first `=`: what follows is the value, and `=` is a cookie octet.
    assert_eq!(
        ours(&[&format!("{SESSION_COOKIE}=ab=cd")]),
        Ok(Some("ab=cd"))
    );
}

/// Each of these breaks the form `name=value` joined by a semicolon and one space, which every cookie jar writes;
/// a parser that read them differently from a proxy in front of the server would be an opening, so none is read.
#[test]
fn a_malformed_header_gives_no_credential_even_when_the_session_cookie_is_in_it() {
    let sid = format!("{SESSION_COOKIE}={SID}");
    for line in [
        format!("{sid};a=b"),
        format!("{sid};  a=b"),
        format!("{sid} ; a=b"),
        format!("{sid}; a=b;"),
        format!("{sid}; a=b; "),
        format!("; {sid}"),
        format!("{sid};; a=b"),
        format!("{sid}; ; a=b"),
        format!("{sid}; a"),
        format!("{sid}; =b"),
        format!("{sid}; a b=c"),
        format!("{sid}; a=b c"),
        format!("{sid}; a=b;c=d"),
        format!("{sid}; a=b\tc"),
        format!("{sid}; a\u{e9}=b"),
        format!("{sid}; a=\u{e9}"),
        format!("{sid}; (a)=b"),
        format!("{sid}; a:b=c"),
        format!("{sid}; a[]=c"),
        format!(" {sid}"),
        format!("{sid} "),
        format!("{sid}\t"),
        format!("{sid}; a=b\r\nCookie: c=d"),
        format!("{sid}; a=b\0"),
        String::new(),
        " ".to_owned(),
        ";".to_owned(),
        "=".to_owned(),
    ] {
        assert_eq!(ours(&[&line]), Err(CookieError::Malformed), "{line:?}");
    }
}

/// The values of other cookies are not read: a quote or a comma in one is what another page on the host wrote, and
/// is no reason to refuse the session. What must hold is that the pair has a name and one visible text value.
#[test]
fn the_values_of_other_cookies_are_not_interpreted() {
    let line = format!("a=\"x,y\\z\"; empty=; b=c=d; {SESSION_COOKIE}={SID}");
    assert_eq!(ours(&[&line]), Ok(Some(SID)));
}

#[test]
fn the_bytes_of_a_header_are_checked_as_bytes() {
    let sid = format!("{SESSION_COOKIE}={SID}");
    for mut bytes in [
        b"a=\xff".to_vec(),
        b"a=\xc3\x28".to_vec(),
        b"\xff=b".to_vec(),
        b"a=b\x00".to_vec(),
        b"a=b\x7f".to_vec(),
        b"a=b\x1f".to_vec(),
    ] {
        bytes.extend_from_slice(b"; ");
        bytes.extend_from_slice(sid.as_bytes());
        let got = cookie_value(SESSION_COOKIE, [bytes.as_slice()]);
        assert_eq!(got, Err(CookieError::Malformed), "{bytes:?}");
    }
}

#[test]
fn a_header_over_the_size_cap_or_with_too_many_cookies_is_refused() {
    let sid = format!("{SESSION_COOKIE}={SID}");
    // At the cap exactly it is read; one byte more is not, and a valid session cookie in it does not help.
    let pad = "p".repeat(MAX_COOKIE_BYTES - sid.len() - "; a=".len());
    let at_cap = format!("{sid}; a={pad}");
    assert_eq!(at_cap.len(), MAX_COOKIE_BYTES);
    assert_eq!(ours(&[&at_cap]), Ok(Some(SID)));
    let over = format!("{at_cap}p");
    assert_eq!(ours(&[&over]), Err(CookieError::TooLarge));
    // The cap is on all the lines together.
    let half = "p".repeat(MAX_COOKIE_BYTES / 2 + 1);
    let a = format!("a={half}");
    let b = format!("b={half}");
    assert_eq!(ours(&[&a, &b]), Err(CookieError::TooLarge));
    assert_eq!(ours(&[&a, &b, &sid]), Err(CookieError::TooLarge));
    // The count of cookies is capped: MAX_COOKIE_PAIRS is read and one more is not.
    let many = |n: usize| {
        let mut parts: Vec<String> = (0..n - 1).map(|i| format!("c{i}=1")).collect();
        parts.push(sid.clone());
        parts.join("; ")
    };
    assert_eq!(ours(&[&many(MAX_COOKIE_PAIRS)]), Ok(Some(SID)));
    assert_eq!(
        ours(&[&many(MAX_COOKIE_PAIRS + 1)]),
        Err(CookieError::TooLarge)
    );
    // Many lines are counted too, not only many pairs in one line.
    let lines: Vec<String> = (0..=MAX_COOKIE_PAIRS).map(|i| format!("c{i}=1")).collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(ours(&refs), Err(CookieError::TooLarge));
}

/// HTTP/2 may carry one cookie header as several lines: they are one list, read in the order they came.
#[test]
fn several_lines_are_one_list() {
    let sid = format!("{SESSION_COOKIE}={SID}");
    assert_eq!(ours(&["a=b", &sid, "c=d"]), Ok(Some(SID)));
    // A line that is not well formed spoils the whole list, wherever it stands and whatever the others hold.
    assert_eq!(ours(&[&sid, "a b=c"]), Err(CookieError::Malformed));
    assert_eq!(ours(&["a b=c", &sid]), Err(CookieError::Malformed));
    assert_eq!(ours(&[&sid, ""]), Err(CookieError::Malformed));
}

#[test]
fn the_value_is_a_view_of_the_header_and_the_errors_say_nothing_of_it() {
    let line = format!("{SESSION_COOKIE}={SID}");
    let got = ours(&[&line]).unwrap().unwrap();
    assert!(std::ptr::eq(
        got.as_ptr(),
        line[SESSION_COOKIE.len() + 1..].as_ptr()
    ));
    let bad = format!("{SESSION_COOKIE}={SID}x\"");
    for e in [
        CookieError::TooLarge,
        CookieError::Malformed,
        CookieError::BadValue,
        CookieError::Repeated,
    ] {
        let shown = format!("{e} {e:?}");
        assert!(!shown.contains(SID) && !shown.contains(&bad), "{shown}");
    }
}
