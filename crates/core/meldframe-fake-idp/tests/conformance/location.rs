//! How a `Location` header names a host, for the conformance list.

/// Whether a `Location` value sends the client to `host`, however the address is written: any scheme in any case, the
/// scheme left out (`//host`), backslashes for slashes, a name and password in front, any port, a trailing dot, a
/// percent-encoded or upper-case host, and no path at all. Only the host decides; a relative reference has none.
pub fn names_host(location: &str, host: &str) -> bool {
    let text = location.trim().replace('\\', "/");
    let rest = match text.find("://") {
        Some(i)
            if text[..i]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) =>
        {
            &text[i + 3..]
        }
        _ => match text.strip_prefix("//") {
            Some(rest) => rest,
            None => return false,
        },
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let hostport = authority.rsplit('@').next().unwrap_or("");
    let name = match hostport.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => hostport,
    };
    percent_decode(name)
        .trim_end_matches('.')
        .eq_ignore_ascii_case(host)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let hex = text
            .get(i + 1..i + 3)
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
