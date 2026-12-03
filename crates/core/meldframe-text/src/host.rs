/// A DNS host name as a browser writes it, the one reader of the repository (the public origin of
/// `meldframe-auth`, the addresses of `meldframe-oidc`): 1 to 253 bytes of lower case letters, digits, hyphens and
/// dots, in labels of 1 to 63 that do not start or end with a hyphen, with at least `min_labels` labels, and a last
/// label that is not a number. The last label is what a URL parser reads to decide that a host is an IPv4 address,
/// in decimal, octal or hexadecimal (`1.2.3.4`, `0x7f000001`, `127.0.0.0x1`, `a.0x7f`), whose spelling then differs
/// from the text; so a last label of digits only, or of `0x` and hexadecimal digits, is refused. A caller that
/// wants a name with a dot in it passes 2; one that accepts `localhost` over https passes 1. With 1, any single-label
/// host passes (`idp`, `meldframe`), not only `localhost`: harmless against an address spelled as a name, since a
/// number is refused whatever the count, and deliberate for the page origin of a deployment on an internal name.
pub fn dns_name(host: &str, min_labels: usize) -> bool {
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let last = host.rsplit('.').next().unwrap_or("");
    let number = last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
    host.len() <= 253
        && host.split('.').count() >= min_labels
        && !number
        && host.split('.').all(label)
}

/// A port as a browser writes it: 1 to 65535 in plain digits with no leading zero, and, when `not` is given, not
/// that number (the scheme's own, which a browser leaves out of an origin).
pub fn port_number(port: &str, not: Option<u16>) -> bool {
    !port.starts_with('0')
        && port.len() <= 5
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| Some(p) != not)
}
