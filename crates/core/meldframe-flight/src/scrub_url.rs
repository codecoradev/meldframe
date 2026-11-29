//! The pass of the scrubber that reads URLs: the user and password of the authority, the query and the fragment (a
//! token travels in either). The scheme, host and path stay, which is what a refusal names (rule D3).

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
        if let Some(user) = url[..first].rfind('@') {
            out.push(start..start + user);
        } else if let Some(user) = url.rfind('@').filter(|_| has_user_part(&url[..first])) {
            // A password with a `/` in it: the authority seems to end early, but `user:pass` before it is no host and
            // port, and an `@` follows in the same token. The path of a profile (`host/@name`) has no `:` before it.
            out.push(start..start + user);
        }
        if let Some(q) = url.find(['?', '#']) {
            // Keep the `?` or `#` so the text still shows that there was one.
            let from = start + q + 1;
            if from < end {
                out.push(from..end);
            }
        }
    }
    out
}

/// True for `user:secret`, false for a host and a port (`host:8080`) and for a host alone.
fn has_user_part(authority: &str) -> bool {
    authority
        .rsplit_once(':')
        .is_some_and(|(_, after)| !after.is_empty() && !after.bytes().all(|b| b.is_ascii_digit()))
}
