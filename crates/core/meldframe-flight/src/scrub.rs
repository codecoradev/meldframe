//! The secret scrubber: the one function that every text leaving the recorder passes, on the way in (a field, a panic
//! payload) and again on the way out (the support bundle).

use std::ops::Range;

use crate::{scrub_keys, scrub_shape, scrub_url};

/// What a removed secret is replaced by. It holds no character that a JSON string or a URL treats as a delimiter, so a
/// scrubbed line is still the line it was.
pub const REDACTED: &str = "[redacted]";
/// The shortest literal [`Scrubber::add_literal`] takes: a shorter text would cut ordinary words out of every message.
pub const MIN_LITERAL: usize = 4;
/// The longest literal, in bytes.
pub const MAX_LITERAL: usize = 256;
/// How many literals a scrubber holds.
pub const MAX_LITERALS: usize = 64;

/// Removes anything shaped like a secret from a text, plus the exact values the process knows are secret.
///
/// The passes, in order: the known literals (the token the shell holds, the text of a file it chose to register), a
/// bearer token, the value of a key that names a secret (`token=`, `"password":`, an environment variable ending in
/// `TOKEN`) and of an `Authorization` or `Cookie` header, a URL's user, query and fragment, and last a run of
/// characters shaped like a token (24 or more of letters and digits with both kinds present, a long hex run, a
/// well-known prefix such as `mf_`, `sk-`, `ghp_` or `eyJ`). It errs towards removing: a long identifier with a digit
/// in it can be taken for a token.
///
/// Limits, so nobody relies on more than is there: a secret with no shape and no key before it (a short password in
/// prose) is not found, and neither is a query in a text that has no `scheme://` and no key before the value. The
/// literals cover those, for the values a shell can name.
#[derive(Debug, Clone, Default)]
pub struct Scrubber {
    pub(crate) literals: Vec<String>,
}

impl Scrubber {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an exact value to remove wherever it appears. Returns false (and registers nothing) for a value
    /// shorter than [`MIN_LITERAL`] or longer than [`MAX_LITERAL`], or when [`MAX_LITERALS`] are held already.
    pub fn add_literal(&mut self, value: &str) -> bool {
        if value.len() < MIN_LITERAL || value.len() > MAX_LITERAL {
            return false;
        }
        if self.literals.iter().any(|l| l == value) {
            return true;
        }
        if self.literals.len() >= MAX_LITERALS {
            return false;
        }
        self.literals.push(value.to_owned());
        true
    }

    /// `text` with every secret removed. Running it again changes nothing.
    pub fn scrub(&self, text: &str) -> String {
        let out = self.literals_only(text);
        let out = pass(&out, scrub_keys::ranges);
        // A range that ended a URL that was already redacted would double the marker.
        let out = pass(&out, scrub_url::ranges).replace(&format!("{REDACTED}{REDACTED}"), REDACTED);
        pass(&out, scrub_shape::ranges)
    }

    /// Like [`Scrubber::scrub`] for a value of a fixed form that the program wrote (a run id, a platform): every rule but
    /// the two that take any 24 letters and digits for a token. A prefix of a credential, a long hexadecimal run and
    /// the rest still go.
    pub fn scrub_known_form(&self, text: &str) -> String {
        let out = self.literals_only(text);
        let out = pass(&out, scrub_keys::ranges);
        let out = pass(&out, scrub_url::ranges).replace(&format!("{REDACTED}{REDACTED}"), REDACTED);
        pass(&out, scrub_shape::ranges_known_form)
    }

    /// `text` with only the registered literals removed (for a value the caller knows is of a fixed, safe form).
    pub fn literals_only(&self, text: &str) -> String {
        let mut out = text.to_owned();
        // Longest first, so a literal that contains another is removed whole.
        let mut literals: Vec<&String> = self.literals.iter().collect();
        literals.sort_by_key(|l| std::cmp::Reverse(l.len()));
        for literal in literals {
            out = out.replace(literal.as_str(), REDACTED);
        }
        out
    }
}

/// [`Scrubber::scrub`] with no literals.
pub fn scrub(text: &str) -> String {
    Scrubber::new().scrub(text)
}

/// `text` with the byte `ranges` replaced by [`REDACTED`]. Ranges may overlap or arrive in any order; each must lie on
/// character boundaries.
fn apply(text: &str, mut ranges: Vec<Range<usize>>) -> String {
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for r in ranges {
        if r.end <= at || r.start >= r.end {
            continue;
        }
        let start = r.start.max(at);
        out.push_str(&text[at..start]);
        out.push_str(REDACTED);
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}

/// Runs one pass: the byte ranges it finds in the text, read with the full-width forms of ASCII folded to ASCII
/// (`ｔｏｋｅｎ＝x` reads as `token=x`) and mapped back to the bytes of the text as it was, replaced by [`REDACTED`].
/// Other look-alike letters (Cyrillic, circled, combined forms) are not folded: that is a limit of the scrubber, not
/// something a caller may rely on.
fn pass(text: &str, ranges: fn(&str) -> Vec<Range<usize>>) -> String {
    let Some((folded, map)) = fold(text) else {
        return apply(text, ranges(text));
    };
    let mapped = ranges(&folded)
        .into_iter()
        .map(|r| map[r.start]..map[r.end])
        .collect();
    apply(text, mapped)
}

/// `text` with the full-width ASCII block (U+FF01 to U+FF5E) and the ideographic space as ASCII, and for each byte of
/// the result the byte of `text` where its character starts (one more entry for the end); `None` when nothing is
/// folded.
fn fold(text: &str) -> Option<(String, Vec<usize>)> {
    if !text
        .chars()
        .any(|c| matches!(c, '\u{FF01}'..='\u{FF5E}' | '\u{3000}'))
    {
        return None;
    }
    let mut folded = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    for (i, c) in text.char_indices() {
        let n = match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            other => other,
        };
        map.extend(std::iter::repeat_n(i, n.len_utf8()));
        folded.push(n);
    }
    map.push(text.len());
    Some((folded, map))
}
