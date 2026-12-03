//! The REST requests of `auth_origin.rs`, one row each: what the request is, the headers it carries, and what the
//! route does with it (the status, the error code, and what the authenticator was asked about).
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use crate::http_common::{APP, COOKIE, EVIL};

/// What a row of a table expects: the status and error code, and what the authenticator was asked about.
pub type Want = (u16, &'static str, &'static [&'static str]);

const OK: Want = (200, "", &["cookie"]);
const REFUSED: Want = (403, "origin_not_allowed", &[]);
const NO_CREDENTIAL: Want = (401, "unauthenticated", &[]);

/// The table of REST requests: what each is, the headers it carries, and what the route does with it.
/// One request of the table: its name, its headers, and the wanted answer.
pub type Row = (&'static str, Vec<(&'static str, &'static str)>, Want);

pub fn table() -> Vec<Row> {
    let cookie = ("cookie", COOKIE);
    let page = ("origin", APP);
    let site = |v| ("sec-fetch-site", v);
    vec![
        ("cookie from the page", vec![cookie, page], OK),
        (
            "cookie, no Origin, same-origin metadata",
            vec![cookie, site("same-origin")],
            OK,
        ),
        ("cookie, no Origin, no metadata", vec![cookie], REFUSED),
        (
            "cookie from another site",
            vec![cookie, ("origin", EVIL)],
            REFUSED,
        ),
        (
            "cookie from another site that says it is the same",
            vec![cookie, ("origin", EVIL), site("same-origin")],
            REFUSED,
        ),
        (
            "cookie, Origin null",
            vec![cookie, ("origin", "null")],
            REFUSED,
        ),
        (
            "cookie, Origin empty",
            vec![cookie, ("origin", "")],
            REFUSED,
        ),
        (
            "cookie, Origin http",
            vec![cookie, ("origin", "http://app.example.com")],
            REFUSED,
        ),
        (
            "cookie, Origin on another port",
            vec![cookie, ("origin", "https://app.example.com:8443")],
            REFUSED,
        ),
        (
            "cookie, Origin in capitals",
            vec![cookie, ("origin", "https://APP.example.com")],
            REFUSED,
        ),
        (
            "cookie, Origin with a trailing dot",
            vec![cookie, ("origin", "https://app.example.com.")],
            REFUSED,
        ),
        (
            "cookie, Origin with a trailing slash",
            vec![cookie, ("origin", "https://app.example.com/")],
            REFUSED,
        ),
        (
            "cookie, Origin with a name",
            vec![cookie, ("origin", "https://app.example.com@evil.example")],
            REFUSED,
        ),
        (
            "cookie, Origin of a sibling",
            vec![cookie, ("origin", "https://x.app.example.com")],
            REFUSED,
        ),
        (
            "cookie, two Origin headers, both good",
            vec![cookie, page, page],
            REFUSED,
        ),
        (
            "cookie, two Origin headers, one good",
            vec![cookie, ("origin", EVIL), page],
            REFUSED,
        ),
        (
            "cookie, no Origin, cross-site metadata",
            vec![cookie, site("cross-site")],
            REFUSED,
        ),
        (
            "cookie, no Origin, same-site metadata",
            vec![cookie, site("same-site")],
            REFUSED,
        ),
        (
            "cookie, no Origin, none metadata",
            vec![cookie, site("none")],
            REFUSED,
        ),
        (
            "cookie, no Origin, metadata in capitals",
            vec![cookie, site("Same-Origin")],
            REFUSED,
        ),
        (
            "cookie, no Origin, metadata twice",
            vec![cookie, site("same-origin"), site("same-origin")],
            REFUSED,
        ),
        // A cookie the route cannot use is no credential, whatever the Origin says; the authenticator is not asked.
        (
            "session cookie twice",
            vec![
                (
                    "cookie",
                    "__Host-mf_sid=sid-alpha-0123456789; __Host-mf_sid=sid-alpha-0123456789",
                ),
                page,
            ],
            NO_CREDENTIAL,
        ),
        (
            "session cookie twice over two lines",
            vec![cookie, ("cookie", "__Host-mf_sid=other"), page],
            NO_CREDENTIAL,
        ),
        (
            "session cookie quoted",
            vec![("cookie", "__Host-mf_sid=\"sid-alpha-0123456789\""), page],
            NO_CREDENTIAL,
        ),
        (
            "session cookie empty",
            vec![("cookie", "__Host-mf_sid="), page],
            NO_CREDENTIAL,
        ),
        (
            "a malformed pair beside it",
            vec![("cookie", "__Host-mf_sid=sid-alpha-0123456789;a=b"), page],
            NO_CREDENTIAL,
        ),
        (
            "the plain name on an https page",
            vec![("cookie", "mf_sid=sid-alpha-0123456789"), page],
            NO_CREDENTIAL,
        ),
        (
            "the name in lower case",
            vec![("cookie", "__host-mf_sid=sid-alpha-0123456789"), page],
            NO_CREDENTIAL,
        ),
        (
            "no session cookie among others",
            vec![("cookie", "a=b; c=d"), page],
            NO_CREDENTIAL,
        ),
        (
            "an empty Cookie header",
            vec![("cookie", ""), page],
            NO_CREDENTIAL,
        ),
        ("no credential at all", vec![page], NO_CREDENTIAL),
        (
            "an unknown session",
            vec![("cookie", "__Host-mf_sid=nope"), page],
            (401, "unauthenticated", &["cookie"]),
        ),
        // The agent: a bearer token is judged by its header alone, with no Origin or any other.
        (
            "bearer, no Origin",
            vec![("authorization", "Bearer dev-token-alpha-1")],
            (200, "", &["bearer"]),
        ),
        (
            "bearer from another site",
            vec![
                ("authorization", "Bearer dev-token-alpha-1"),
                ("origin", EVIL),
            ],
            (200, "", &["bearer"]),
        ),
        (
            "bearer and a good cookie from another site",
            vec![
                ("authorization", "Bearer dev-token-alpha-1"),
                cookie,
                ("origin", EVIL),
            ],
            (200, "", &["bearer"]),
        ),
        (
            "bearer and a spoiled cookie",
            vec![
                ("authorization", "Bearer dev-token-alpha-1"),
                ("cookie", "__Host-mf_sid=a; __Host-mf_sid=a"),
            ],
            (200, "", &["bearer"]),
        ),
        (
            "a wrong bearer and a good cookie",
            vec![("authorization", "Bearer nope"), cookie, page],
            (401, "unauthenticated", &["bearer"]),
        ),
        (
            "Basic and a good cookie",
            vec![("authorization", "Basic dev-token-alpha-1"), cookie, page],
            NO_CREDENTIAL,
        ),
        (
            "an empty Authorization and a good cookie",
            vec![("authorization", ""), cookie, page],
            NO_CREDENTIAL,
        ),
        (
            "two Authorization headers and a good cookie",
            vec![
                ("authorization", "Bearer dev-token-alpha-1"),
                ("authorization", "Bearer dev-token-alpha-1"),
                cookie,
                page,
            ],
            NO_CREDENTIAL,
        ),
    ]
}
