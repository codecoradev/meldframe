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
/// How many times the passes read a text again, at most, to reach a text they leave as it is.
const MAX_ROUNDS: usize = 8;

/// Removes what looks like a secret from a text, plus the exact values the process registered. It is a best-effort
/// filter: the crate doc lists what it is not promised to find, and the protection that matters is that events carry
/// typed fields and free text goes through `Value::Untrusted`.
///
/// What it reads: the registered literals, a bearer token, the value of a key that names a secret (`token=`,
/// `"password":`, an environment variable ending in `TOKEN`) and of an `Authorization` or `Cookie` header, a URL's user,
/// query and fragment, and a run of characters shaped like a token (24 or more of letters and digits with both kinds
/// present, a long hex run, a well-known prefix such as `mf_`, `sk-`, `ghp_` or `eyJ`). It errs towards removing: a long
/// identifier with a digit in it can be taken for a token.
#[derive(Debug, Clone, Default)]
pub struct Scrubber {
    pub(crate) literals: Vec<String>,
}

impl Scrubber {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an exact value to remove wherever it appears. Returns false (and registers nothing) for a value
    /// shorter than [`MIN_LITERAL`] or longer than [`MAX_LITERAL`], one that is a part of [`REDACTED`] or holds it (the
    /// marker would then be found again in a text that was scrubbed), or when [`MAX_LITERALS`] are held already.
    pub fn add_literal(&mut self, value: &str) -> bool {
        if value.len() < MIN_LITERAL
            || value.len() > MAX_LITERAL
            || REDACTED.contains(value)
            || value.contains(REDACTED)
        {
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
        self.run(text, true)
    }

    /// Like [`Scrubber::scrub`] for a value of a fixed form that the program wrote (a run id, a platform): every rule but
    /// the two that take any 24 letters and digits for a token. A prefix of a credential, a long hexadecimal run and
    /// the rest still go.
    pub fn scrub_known_form(&self, text: &str) -> String {
        self.run(text, false)
    }

    /// `text` with only the registered literals removed.
    pub fn literals_only(&self, text: &str) -> String {
        apply(text, self.literal_ranges(text))
    }

    /// All the rules read the same text, and the ranges they find are joined (overlapping or touching ones make one
    /// marker), so a literal inside the value of a key goes with the whole value and the result does not depend on
    /// the order of the passes. The text is read with full-width ASCII folded to ASCII.
    ///
    /// A marker changes what stands around it (`hunter2pw` registered, and `hunter2pweyJ...` loses the start that the
    /// prefix rule reads), so the passes run again on what they left until nothing changes (at most [`MAX_ROUNDS`]
    /// times), which makes scrubbing what was scrubbed change nothing. A text with nothing in it is read once.
    fn run(&self, text: &str, plain: bool) -> String {
        let mut out = self.run_once(text, plain);
        for _ in 1..MAX_ROUNDS {
            if out == text {
                break;
            }
            let next = self.run_once(&out, plain);
            if next == out {
                break;
            }
            out = next;
        }
        out
    }

    fn run_once(&self, text: &str, plain: bool) -> String {
        let mut ranges = self.literal_ranges(text);
        let folded = fold(text);
        let (read, map) = match &folded {
            Some((f, m)) => (f.as_str(), Some(m)),
            None => (text, None),
        };
        let mut found = scrub_keys::ranges(read);
        found.extend(scrub_url::ranges(read));
        found.extend(if plain {
            scrub_shape::ranges(read)
        } else {
            scrub_shape::ranges_known_form(read)
        });
        ranges.extend(found.into_iter().map(|r| match map {
            Some(m) => m[r.start]..m[r.end],
            None => r,
        }));
        apply(text, ranges)
    }

    /// Every place a registered literal stands, overlapping ones too (`aa` in `aaa` is two places), as byte ranges.
    fn literal_ranges(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for literal in &self.literals {
            find_all(text.as_bytes(), literal.as_bytes(), &mut out);
        }
        out
    }
}

/// Every place `pattern` stands in `text`, overlapping ones included, in one walk of the text (Knuth-Morris-Pratt), so
/// a literal that overlaps itself costs no more than any other. Both are UTF-8, so a match starts on a character.
fn find_all(text: &[u8], pattern: &[u8], out: &mut Vec<Range<usize>>) {
    let mut fail = vec![0usize; pattern.len()];
    let mut k = 0;
    for i in 1..pattern.len() {
        while k > 0 && pattern[i] != pattern[k] {
            k = fail[k - 1];
        }
        if pattern[i] == pattern[k] {
            k += 1;
        }
        fail[i] = k;
    }
    let mut k = 0;
    for (i, b) in text.iter().enumerate() {
        while k > 0 && *b != pattern[k] {
            k = fail[k - 1];
        }
        if *b == pattern[k] {
            k += 1;
        }
        if k == pattern.len() {
            out.push(i + 1 - k..i + 1);
            k = fail[k - 1];
        }
    }
}

/// [`Scrubber::scrub`] with no literals.
pub fn scrub(text: &str) -> String {
    Scrubber::new().scrub(text)
}

/// `text` with the byte `ranges` replaced by [`REDACTED`]. Ranges may overlap, touch or arrive in any order; each
/// must lie on character boundaries. Ranges that overlap or touch make one marker, and a marker that stands next to
/// another one (also one that was in the text) is joined with it, until no two are left side by side: so scrubbing
/// what was scrubbed changes nothing.
fn apply(text: &str, mut ranges: Vec<Range<usize>>) -> String {
    ranges.retain(|r| r.start < r.end);
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut open: Option<Range<usize>> = None;
    for r in ranges {
        match &mut open {
            Some(cur) if r.start <= cur.end => cur.end = cur.end.max(r.end),
            _ => {
                if let Some(cur) = open.replace(r) {
                    out.push_str(&text[at..cur.start]);
                    out.push_str(REDACTED);
                    at = cur.end;
                }
            }
        }
    }
    if let Some(cur) = open {
        out.push_str(&text[at..cur.start]);
        out.push_str(REDACTED);
        at = cur.end;
    }
    out.push_str(&text[at..]);
    join_markers(out)
}

/// Joins markers that stand side by side into one, until none do.
fn join_markers(mut text: String) -> String {
    let double = format!("{REDACTED}{REDACTED}");
    while text.contains(&double) {
        text = text.replace(&double, REDACTED);
    }
    text
}

/// `text` with the full-width ASCII block (U+FF01 to U+FF5E) and the spaces of other scripts (no-break, the en and em
/// spaces, the ideographic one) as ASCII, and for each byte of the result the byte of `text` where its character starts
/// (one more entry for the end); `None` when nothing is folded. Other look-alike letters (Cyrillic, circled, combined
/// forms) are not folded: that is a limit of the scrubber, not something a caller may rely on.
fn fold(text: &str) -> Option<(String, Vec<usize>)> {
    let folds = |c: char| {
        matches!(
            c,
            '\u{FF01}'..='\u{FF5E}' | '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
        )
    };
    if !text.chars().any(folds) {
        return None;
    }
    let mut folded = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    for (i, c) in text.char_indices() {
        let n = match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            c if folds(c) => ' ',
            other => other,
        };
        map.extend(std::iter::repeat_n(i, n.len_utf8()));
        folded.push(n);
    }
    map.push(text.len());
    Some((folded, map))
}
