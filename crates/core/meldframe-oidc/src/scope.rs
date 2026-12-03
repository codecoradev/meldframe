//! The `scope` of an access token and the three risk tiers it can name on the wire (ADR-0022).
//!
//! The text is split by the grammar of RFC 6749 section 3.3 and bounded: words of visible ASCII but the quote and the
//! backslash, separated by one space and by nothing else, at most [`MAX_SCOPE_BYTES`] bytes and [`MAX_SCOPES`] words
//! (a text with a space too many, a quote or a non-ASCII character is not read at all, so the one word that says
//! `meldframe:delete` is never in doubt). A word that appears twice is read once, at its first place: a repeat says
//! nothing the first did not, so it buys no reach and is not worth refusing a token for. Words are compared as they
//! are written: `Meldframe:Read` is not a tier. Unknown words are ignored (a token carries `openid` and
//! `offline_access` beside the tiers), never an error.
//!
//! The tiers travel as three independent words, [`SCOPE_READ`], [`SCOPE_CHANGE`] and [`SCOPE_DELETE`] (the wire form of
//! Read, Change and Delete; the OAuth parameter is the one place the word "scope" is kept). A [`TierSet`] is the
//! set a token names, or the set a grant's cap allows; a token's tiers are only ever intersected with the cap, so a
//! token can lower what a grant reaches and never raise it.

/// The most bytes of a `scope` text (ADR-0022).
pub const MAX_SCOPE_BYTES: usize = 512;
/// The most words of a `scope` text (ADR-0022).
pub const MAX_SCOPES: usize = 16;
/// The wire word of the Read tier.
pub const SCOPE_READ: &str = "meldframe:read";
/// The wire word of the Change tier.
pub const SCOPE_CHANGE: &str = "meldframe:change";
/// The wire word of the Delete tier.
pub const SCOPE_DELETE: &str = "meldframe:delete";

/// Why a `scope` is not read. The words say which rule and never repeat anything the token said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeError {
    /// There is no `scope` claim.
    Missing,
    /// The claim is not a string (a list of words, `null`, a number).
    NotText,
    /// Over [`MAX_SCOPE_BYTES`] bytes; judged first, before any other rule reads the text.
    TooLong,
    /// The text is empty.
    Empty,
    /// A word is empty (a space at an end, two in a row) or has a byte outside the grammar (a tab, a newline, a quote, a
    /// backslash, a control, a byte of a non-ASCII character).
    Malformed,
    /// More than [`MAX_SCOPES`] words (counted as written, before a repeat is dropped).
    TooMany,
}

impl ScopeError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            ScopeError::Missing => "scope_missing",
            ScopeError::NotText => "scope_not_text",
            ScopeError::TooLong => "scope_too_long",
            ScopeError::Empty => "scope_empty",
            ScopeError::Malformed => "scope_malformed",
            ScopeError::TooMany => "scope_too_many",
        }
    }
}

crate::code::text_of_code!(ScopeError);

/// The words of a `scope` text, in order of first appearance, none twice. The checks run in the order of
/// [`ScopeError`]: bytes, empty, grammar, count; a repeat is dropped, not refused.
pub fn scope_words(text: &str) -> Result<Vec<String>, ScopeError> {
    if text.len() > MAX_SCOPE_BYTES {
        return Err(ScopeError::TooLong);
    }
    if text.is_empty() {
        return Err(ScopeError::Empty);
    }
    let words: Vec<&str> = text.split(' ').collect();
    // RFC 6749: scope-token = 1*( %x21 / %x23-5B / %x5D-7E ), so no space, no `"`, no `\`, nothing outside ASCII.
    let word = |w: &&str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| matches!(b, 0x21 | 0x23..=0x5b | 0x5d..=0x7e))
    };
    if !words.iter().all(word) {
        return Err(ScopeError::Malformed);
    }
    if words.len() > MAX_SCOPES {
        return Err(ScopeError::TooMany);
    }
    let mut read: Vec<String> = Vec::with_capacity(words.len());
    for word in words {
        if !read.iter().any(|w| w == word) {
            read.push(word.to_owned());
        }
    }
    Ok(read)
}

/// A set of the three risk tiers: what a token names, or what a grant's cap allows. The default is no tier at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TierSet {
    read: bool,
    change: bool,
    delete: bool,
}

impl TierSet {
    /// No tier: not even a read.
    pub fn none() -> Self {
        Self::default()
    }
    /// Every tier.
    pub fn all() -> Self {
        Self::new(true, true, true)
    }
    /// The tiers listed. They are independent: Delete does not bring Change, and Change does not bring Read.
    pub fn new(read: bool, change: bool, delete: bool) -> Self {
        TierSet {
            read,
            change,
            delete,
        }
    }
    /// The tiers `words` name: the three wire words, exactly, and nothing that only looks like one. Other words are
    /// ignored.
    pub fn from_words<S: AsRef<str>>(words: &[S]) -> Self {
        let has = |tier: &str| words.iter().any(|w| w.as_ref() == tier);
        Self::new(has(SCOPE_READ), has(SCOPE_CHANGE), has(SCOPE_DELETE))
    }
    /// Whether Read is in the set.
    pub fn read(&self) -> bool {
        self.read
    }
    /// Whether Change is in the set.
    pub fn change(&self) -> bool {
        self.change
    }
    /// Whether Delete is in the set.
    pub fn delete(&self) -> bool {
        self.delete
    }
    /// Whether no tier is in the set.
    pub fn is_empty(&self) -> bool {
        *self == Self::none()
    }
    /// The tiers in both sets.
    pub fn intersect(self, other: TierSet) -> TierSet {
        Self::new(
            self.read && other.read,
            self.change && other.change,
            self.delete && other.delete,
        )
    }
    /// The wire words of the set, in the order Read, Change, Delete.
    pub fn words(&self) -> Vec<&'static str> {
        [
            (self.read, SCOPE_READ),
            (self.change, SCOPE_CHANGE),
            (self.delete, SCOPE_DELETE),
        ]
        .into_iter()
        .filter_map(|(on, word)| on.then_some(word))
        .collect()
    }
}
