//! How an operator sets the minimum client version (E8.1.8): `MELDFRAME_MIN_CLIENT_VERSION`, one `kind=version` entry
//! for each kind that has one. Unset changes nothing; a bad value stops the start and names the variable.

use meldframe_host::{ClientKind, ClientVersion};
use meldframe_server::settings::{MIN_CLIENT_VERSION, Settings};
use std::collections::HashMap;

fn settings(value: Option<&str>) -> Result<Settings, String> {
    let map: HashMap<&str, String> = value
        .map(|v| (MIN_CLIENT_VERSION, v.to_owned()))
        .into_iter()
        .collect();
    Settings::from_lookup(|name| map.get(name).cloned())
}

#[test]
fn unset_sets_no_minimum_and_changes_nothing_else() {
    let s = settings(None).unwrap();
    assert!(s.min_client_versions.is_empty());
    assert_eq!(s, Settings::default());
    assert!(
        s.summary().contains("min_client_version=none"),
        "{}",
        s.summary()
    );
}

#[test]
fn a_list_sets_the_minimum_of_the_kinds_it_names() {
    let s = settings(Some("desktop=0.3.0, web = 1.2.0")).unwrap();
    let min = s.min_client_versions;
    assert_eq!(min.get(ClientKind::Desktop), ClientVersion::parse("0.3.0"));
    assert_eq!(min.get(ClientKind::Web), ClientVersion::parse("1.2.0"));
    assert_eq!(min.get(ClientKind::Agent), None);
    assert!(
        s.summary()
            .contains("min_client_version=web=1.2.0,desktop=0.3.0"),
        "{}",
        s.summary()
    );
}

#[test]
fn a_bad_value_is_an_error_that_names_the_variable() {
    for bad in [
        "",
        " ",
        "0.3.0",
        "desktop",
        "desktop=0.3",
        "desktop=v0.3.0",
        "phone=1.0.0",
        "desktop=0.3.0,desktop=0.4.0",
        "desktop=0.3.0,",
    ] {
        let err = settings(Some(bad)).unwrap_err();
        assert!(err.contains(MIN_CLIENT_VERSION), "{bad:?}: {err}");
    }
}
