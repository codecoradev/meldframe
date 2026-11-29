//! The version a client says it is, and the minimum a server sets for a kind (E8.1.8). The version is a claim of the
//! caller, so the parser is strict and the answer for an absent or unreadable claim is a refusal, never a pass.

use meldframe_host::{ClientKind, ClientVersion, MinVersions, VersionRefusal};

fn v(text: &str) -> ClientVersion {
    ClientVersion::parse(text).unwrap_or_else(|| panic!("{text:?} should parse"))
}

#[test]
fn a_version_is_three_plain_numbers_and_orders_by_number_not_by_text() {
    assert_eq!(v("0.3.0").to_string(), "0.3.0");
    assert_eq!(v("10.0.0").to_string(), "10.0.0");
    assert!(v("0.9.0") < v("0.10.0"), "numbers, not text");
    assert!(v("0.3.9") < v("0.4.0"));
    assert!(v("1.0.0") > v("0.99.99"));
    assert_eq!(v("0.3.0"), v("0.3.0"));
    assert_eq!(v("999999999.999999999.999999999").to_string().len(), 29);
}

#[test]
fn anything_else_is_not_a_version() {
    for bad in [
        "",
        "1",
        "1.2",
        "1.2.3.4",
        "1.2.",
        ".1.2",
        "1..2",
        "v1.2.3",
        "1.2.3-beta",
        "1.2.3+build",
        " 1.2.3",
        "1.2.3 ",
        "1.2.-3",
        "+1.2.3",
        "01.2.3",
        "1.02.3",
        "1.2.03",
        "1.2.x",
        "a.b.c",
        "1000000000.0.0",
        "99999999999999999999.0.0",
        "\u{0664}.0.0",
        "1,2,3",
        "1.2.3\n",
        "0.0.0\u{0}",
    ] {
        assert_eq!(ClientVersion::parse(bad), None, "{bad:?}");
    }
    assert_eq!(ClientVersion::parse(&"1".repeat(40)), None);
}

#[test]
fn the_minimum_is_per_kind_and_a_bad_list_is_an_error() {
    let m = MinVersions::parse(" desktop = 0.3.0 , web=1.0.0 ").unwrap();
    assert_eq!(m.get(ClientKind::Desktop), Some(v("0.3.0")));
    assert_eq!(m.get(ClientKind::Web), Some(v("1.0.0")));
    assert_eq!(m.get(ClientKind::Agent), None);
    assert!(!m.is_empty());
    assert!(MinVersions::default().is_empty());
    assert_eq!(m.names(), "web=1.0.0, desktop=0.3.0");
    for bad in [
        "",
        " ",
        "desktop",
        "desktop=",
        "=0.3.0",
        "desktop=0.3",
        "desktop=0.3.0,",
        "desktop=0.3.0,desktop=0.4.0",
        "phone=1.0.0",
        "Desktop=0.3.0",
        "desktop=0.3.0;web=1.0.0",
        "desktop=0.3.0=1",
    ] {
        assert!(MinVersions::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_kind_with_no_minimum_is_never_asked_for_a_version() {
    let m = MinVersions::parse("desktop=0.3.0").unwrap();
    for claim in [None, Some(""), Some("garbage"), Some("0.0.1")] {
        assert_eq!(m.check(ClientKind::Web, claim), Ok(()), "{claim:?}");
        assert_eq!(m.check(ClientKind::Agent, claim), Ok(()), "{claim:?}");
    }
    assert_eq!(
        MinVersions::default().check(ClientKind::Desktop, None),
        Ok(())
    );
}

#[test]
fn a_kind_with_a_minimum_needs_a_claim_that_reaches_it() {
    let m = MinVersions::parse("desktop=0.3.0").unwrap();
    let min = v("0.3.0");
    let kind = ClientKind::Desktop;
    assert_eq!(m.check(kind, Some("0.3.0")), Ok(()));
    assert_eq!(m.check(kind, Some("0.3.1")), Ok(()));
    assert_eq!(m.check(kind, Some("1.0.0")), Ok(()));
    assert_eq!(
        m.check(kind, Some("0.2.9")),
        Err(VersionRefusal::TooOld {
            claimed: v("0.2.9"),
            min
        })
    );
    assert_eq!(m.check(kind, None), Err(VersionRefusal::Missing { min }));
    for bad in ["", "0.3", "latest", "0.3.0-rc1", "1.0.0 "] {
        assert_eq!(
            m.check(kind, Some(bad)),
            Err(VersionRefusal::Malformed { min }),
            "{bad:?}"
        );
    }
}
