//! `MELDFRAME_TRUSTED_PROXIES`: a list of addresses, and a typo is an error and not a silent "trust nobody".

use meldframe_identity_wire::{TRUSTED_PROXIES, trusted_proxies};
use std::net::IpAddr;

#[test]
fn a_comma_separated_list_of_addresses_is_read_and_blanks_are_ignored() {
    let got = trusted_proxies(" 127.0.0.1 , ::1,, 10.0.0.2 ").unwrap();
    let want: Vec<IpAddr> = ["127.0.0.1", "::1", "10.0.0.2"]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(got, want);
    assert!(trusted_proxies("").unwrap().is_empty());
}

#[test]
fn an_entry_that_is_not_an_address_names_the_variable_and_is_an_error() {
    for bad in ["10.0.0.0/8", "proxy.example", "127.0.0.1,nope", "1.2.3"] {
        let err = trusted_proxies(bad).unwrap_err();
        assert!(err.contains(TRUSTED_PROXIES), "{bad}: {err}");
    }
}
