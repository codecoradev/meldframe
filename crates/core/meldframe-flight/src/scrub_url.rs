//! The pass of the scrubber that reads URLs: the user and password of the authority, the query and the fragment (a
//! token travels in either). The scheme, host and path stay, which is what a refusal names (rule D3).

use std::ops::Range;

use crate::scrub::{REDACTED, apply};

fn ends_url(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b'\\' | b'<' | b'>')
}

pub(crate) fn redact(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (at, _) in text.match_indices("://") {
        let start = at + 3;
        let end = bytes[start..]
            .iter()
            .position(|b| ends_url(*b))
            .map_or(bytes.len(), |n| start + n);
        let url = &text[start..end];
        let authority_end = url.find(['/', '?', '#']).unwrap_or(url.len());
        if let Some(user) = url[..authority_end].rfind('@') {
            ranges.push(start..start + user);
        }
        if let Some(q) = url.find(['?', '#']) {
            // Keep the `?` or `#` so the text still shows that there was one.
            let from = start + q + 1;
            if from < end {
                ranges.push(from..end);
            }
        }
    }
    let out = apply(text, ranges);
    // A range that ended a URL that was already redacted would double the marker.
    out.replace(&format!("{REDACTED}{REDACTED}"), REDACTED)
}
