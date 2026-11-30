//! The pass of the scrubber that reads URLs: the user and password of the authority, the query and the fragment (a
//! token travels in either).
//!
//! The scheme, host and path stay, which is what a refusal names (rule D3).

use std::ops::Range;

fn ends_url(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b'\\' | b'<' | b'>')
}

/// The ranges to remove. A `://` inside the URL that was read last is part of it (a query that holds a URL), so the
/// walk goes on from where that URL ended and every byte is read once.
pub(crate) fn ranges(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut read_to = 0;
    for (at, _) in text.match_indices("://") {
        if at < read_to {
            continue;
        }
        let start = at + 3;
        let end = bytes[start..]
            .iter()
            .position(|b| ends_url(*b))
            .map_or(bytes.len(), |n| start + n);
        read_to = end;
        let url = &text[start..end];
        let first = url.find(['/', '?', '#']).unwrap_or(url.len());
        // The part after the user, where the path, query and fragment are looked for.
        let mut rest = 0;
        if let Some(user) = url[..first].rfind('@') {
            out.push(start..start + user);
            rest = user + 1;
        } else if let Some(user) = url.rfind('@').filter(|_| has_user_part(&url[..first])) {
            // A password with a `/`, `?` or `#` in it: the authority seems to end early, but `user:secret` before it is
            // no host and port, and an `@` follows in the same token.
            out.push(start..start + user);
            rest = user + 1;
        }
        if let Some(q) = url[rest..].find(['?', '#']) {
            // Keep the `?` or `#` so the text still shows that there was one.
            let from = start + rest + q + 1;
            if from < end {
                out.push(from..end);
            }
        }
    }
    out
}

/// True for `user:secret`, false for a host (`host`) and for a host and a port (`host.example:8080`). A part after the
/// colon that is all digits is a port when the part before it looks like a host (a dot in it, or `localhost`) and a
/// password otherwise (`user:1234`); a path with an `@` in it after a host and port (`host.example:8080/@bob`) is not a
/// user.
fn has_user_part(authority: &str) -> bool {
    let Some((name, after)) = authority.rsplit_once(':') else {
        return false;
    };
    if after.is_empty() {
        return false;
    }
    !after.bytes().all(|b| b.is_ascii_digit())
        || !(name.contains('.') || name.eq_ignore_ascii_case("localhost"))
}
