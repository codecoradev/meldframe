//! The two cookies of a sign-in, as `Set-Cookie` values, and how a request's cookie is read.
//!
//! Both are `HttpOnly; SameSite=Lax; Path=/` with no `Domain`, and `Secure` wherever the public origin is https (a
//! `__Host-` name, which a browser refuses unless the cookie is `Secure`, has no `Domain` and has `Path=/`). `Lax`, not
//! `Strict`, because the redirect back from the provider is a cross-site top-level navigation, which a `Strict` cookie
//! would not go with. The login cookie binds a login attempt to the browser that began it and lives as long as the
//! attempt; the session cookie lives as long as the absolute limit of a session. A value is 43 characters of base64url,
//! so it needs no quoting.

use axum::http::{HeaderMap, HeaderValue, header};
use meldframe_auth::{PublicOrigin, cookie_value};

/// How long the login cookie lives, in seconds: the life of an attempt (ADR-0022: `Max-Age=600`).
pub(crate) const LOGIN_MAX_AGE_SECS: u64 = 600;

/// A `Set-Cookie` value for `name`. `max_age` of 0 clears the cookie.
fn cookie(name: &str, value: &str, secure: bool, max_age: u64) -> HeaderValue {
    let secure = if secure { "Secure; " } else { "" };
    let text = format!("{name}={value}; {secure}HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}");
    // The name is one of ours and the value is base64url or empty: nothing here can be refused as a header value.
    HeaderValue::from_str(&text).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// The login cookie of a new attempt.
pub(crate) fn login_set(public: &PublicOrigin, value: &str) -> HeaderValue {
    cookie(
        public.login_cookie(),
        value,
        public.is_secure(),
        LOGIN_MAX_AGE_SECS,
    )
}

/// The login cookie, cleared.
pub(crate) fn login_clear(public: &PublicOrigin) -> HeaderValue {
    cookie(public.login_cookie(), "", public.is_secure(), 0)
}

/// The session cookie of a new session, living `max_age` seconds.
pub(crate) fn session_set(public: &PublicOrigin, value: &str, max_age: u64) -> HeaderValue {
    cookie(public.session_cookie(), value, public.is_secure(), max_age)
}

/// The session cookie, cleared.
pub(crate) fn session_clear(public: &PublicOrigin) -> HeaderValue {
    cookie(public.session_cookie(), "", public.is_secure(), 0)
}

/// The value of the cookie `name` of a request: `None` when there is none, and also when the `Cookie` header breaks a
/// rule of `meldframe-auth` (a header read differently from a proxy in front of the server would be an opening).
pub(crate) fn read<'h>(headers: &'h HeaderMap, name: &str) -> Option<&'h str> {
    let lines = headers.get_all(header::COOKIE).iter().map(|v| v.as_bytes());
    cookie_value(name, lines).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn public(text: &str) -> PublicOrigin {
        PublicOrigin::parse(text).unwrap()
    }

    #[test]
    fn the_attributes_are_the_ones_of_the_adr_in_its_order() {
        let https = public("https://app.example.com");
        assert_eq!(
            login_set(&https, "abc").to_str().unwrap(),
            "__Host-mf_login=abc; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=600"
        );
        assert_eq!(
            session_set(&https, "abc", 86_400).to_str().unwrap(),
            "__Host-mf_sid=abc; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=86400"
        );
        assert_eq!(
            login_clear(&https).to_str().unwrap(),
            "__Host-mf_login=; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"
        );
        assert_eq!(
            session_clear(&https).to_str().unwrap(),
            "__Host-mf_sid=; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"
        );
    }

    #[test]
    fn plain_http_on_loopback_has_the_plain_names_and_no_secure() {
        let dev = public("http://127.0.0.1:8080");
        assert_eq!(
            login_set(&dev, "abc").to_str().unwrap(),
            "mf_login=abc; HttpOnly; SameSite=Lax; Path=/; Max-Age=600"
        );
        assert_eq!(
            session_set(&dev, "abc", 60).to_str().unwrap(),
            "mf_sid=abc; HttpOnly; SameSite=Lax; Path=/; Max-Age=60"
        );
    }

    #[test]
    fn a_cookie_header_that_breaks_a_rule_reads_no_cookie() {
        let mut headers = HeaderMap::new();
        headers.append(header::COOKIE, HeaderValue::from_static("a=1; b"));
        assert_eq!(read(&headers, "a"), None);
        let mut headers = HeaderMap::new();
        headers.append(
            header::COOKIE,
            HeaderValue::from_static("__Host-mf_login=x; __Host-mf_login=y"),
        );
        assert_eq!(read(&headers, "__Host-mf_login"), None);
    }
}
