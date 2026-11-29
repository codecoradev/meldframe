//! The version a client says it is, and the least version a server accepts for a kind of client (E8.1.8).
//!
//! The version is a claim of the caller, sent in a request header; the kind it is judged against comes from the
//! credential (`client.rs`). A server sets a minimum for the kinds it wants kept up to date (a desktop build is
//! distributed, so it can be old); a kind with no minimum is never asked for a version.

use crate::client::ClientKind;
use std::fmt;

/// A version as `major.minor.patch`: three decimal numbers, nothing else (no prefix, pre-release or build part).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientVersion {
    major: u32,
    minor: u32,
    patch: u32,
}

/// Digits in one number; nine always fit a `u32` and leave a claim at most 29 bytes long.
const MAX_DIGITS: usize = 9;

impl ClientVersion {
    /// The version in `text`, or `None` for anything that is not exactly `major.minor.patch`: three numbers of 1 to 9
    /// ASCII digits with no leading zero (except `0` itself), no sign, no space.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.');
        let (major, minor, patch) = (
            part(parts.next()?)?,
            part(parts.next()?)?,
            part(parts.next()?)?,
        );
        parts.next().is_none().then_some(ClientVersion {
            major,
            minor,
            patch,
        })
    }
}

fn part(text: &str) -> Option<u32> {
    let plain = !text.is_empty()
        && text.len() <= MAX_DIGITS
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    plain.then(|| text.parse().ok()).flatten()
}

impl fmt::Display for ClientVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Why a client that has to state its version was turned away. Each carries the minimum, so the message can name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionRefusal {
    /// The kind has a minimum and the call stated no version.
    Missing { min: ClientVersion },
    /// The call stated something that is not `major.minor.patch`.
    Malformed { min: ClientVersion },
    /// The stated version is below the minimum.
    TooOld {
        claimed: ClientVersion,
        min: ClientVersion,
    },
}

/// The least version accepted for each kind; a kind with none is not checked. The default has no minimum at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MinVersions([Option<ClientVersion>; ClientKind::ALL.len()]);

impl MinVersions {
    /// A list of `kind=version` entries, comma separated (`desktop=0.3.0,web=1.2.0`), spaces around a part ignored.
    /// An empty list, an empty entry, an unknown kind, a bad version and a kind named twice are errors: a typo must
    /// not leave a kind unchecked, and a second value for a kind would hide which one was meant.
    pub fn parse(list: &str) -> Result<Self, String> {
        let mut min = MinVersions::default();
        for entry in list.split(',').map(str::trim) {
            let bad = || format!("{entry:?} is not kind=major.minor.patch, such as desktop=0.3.0");
            let (kind, version) = entry.split_once('=').ok_or_else(bad)?;
            let kind = ClientKind::parse(kind.trim()).ok_or_else(bad)?;
            let version = ClientVersion::parse(version.trim()).ok_or_else(bad)?;
            let slot = &mut min.0[kind.index()];
            if slot.replace(version).is_some() {
                return Err(format!("{kind} has two minimum versions"));
            }
        }
        Ok(min)
    }

    /// The minimum for `kind`, if the server sets one.
    pub fn get(&self, kind: ClientKind) -> Option<ClientVersion> {
        self.0[kind.index()]
    }

    /// True when no kind has a minimum.
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// The minimums as `kind=version`, comma separated in kind order, for the log at start.
    pub fn names(&self) -> String {
        let list: Vec<String> = ClientKind::ALL
            .into_iter()
            .filter_map(|k| self.get(k).map(|v| format!("{k}={v}")))
            .collect();
        list.join(", ")
    }

    /// Judge a call of `kind` that stated `claimed` (the text of its version header, `None` when it sent none). A kind
    /// with no minimum passes whatever it stated; a kind with one must state a version that reaches it.
    pub fn check(&self, kind: ClientKind, claimed: Option<&str>) -> Result<(), VersionRefusal> {
        let Some(min) = self.get(kind) else {
            return Ok(());
        };
        let Some(text) = claimed else {
            return Err(VersionRefusal::Missing { min });
        };
        match ClientVersion::parse(text) {
            None => Err(VersionRefusal::Malformed { min }),
            Some(claimed) if claimed < min => Err(VersionRefusal::TooOld { claimed, min }),
            Some(_) => Ok(()),
        }
    }
}
