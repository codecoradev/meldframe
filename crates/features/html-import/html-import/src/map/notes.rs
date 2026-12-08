//! What one node could not take: the properties that were refused ([`Lost`]) and the values that were changed to the
//! nearest the model holds ([`Change`]). Everything here comes from the HTML, so it is made safe to show where it
//! enters (rule U9): the display profile for a value, the strict one for a property name, each cut.

use meldframe_text::{Profile, sanitize_clip};
use std::collections::BTreeSet;

/// The most entries of each list a node keeps (a starting guess, as the other bounds of the importer).
const MAX_PER_NODE: usize = 32;
const MAX_VALUE: usize = 80;

/// A value changed to the nearest the model holds: `property` was `from` in the source and is `to` in the node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub property: String,
    pub from: String,
    pub to: String,
}

/// A property that was not carried. `value` is cut to 80 characters; `code` is a stable reason
/// (`refused_not_modelled`, `var_undefined`, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost {
    pub property: String,
    pub value: String,
    pub code: String,
}

/// The two lists of a node, filled while it is read. A property is listed once.
#[derive(Debug, Default, Clone)]
pub(crate) struct Notes {
    pub approx: Vec<Change>,
    pub lost: Vec<Lost>,
    /// The properties left out of `approx` because it was full: a property said twice is one line.
    approx_over: BTreeSet<String>,
    /// The same for `lost`, which `strict` counts.
    lost_over: BTreeSet<String>,
}

fn show(s: &str) -> String {
    sanitize_clip(s, Profile::Display, MAX_VALUE, usize::MAX)
}

impl Notes {
    /// Take what `other` lists.
    pub fn merge(&mut self, other: Notes) {
        for c in other.approx {
            self.change(&c.property, &c.from, &c.to);
        }
        for l in other.lost {
            self.lose(&l.property, &l.value, &l.code);
        }
        self.approx_over.extend(other.approx_over);
        self.lost_over.extend(other.lost_over);
    }

    /// How many lines `approx` would hold past its bound.
    pub fn approx_omitted(&self) -> usize {
        self.approx_over.len()
    }

    /// How many lines `lost` would hold past its bound.
    pub fn lost_omitted(&self) -> usize {
        self.lost_over.len()
    }

    /// `property` was read as `to` where the source said `from`.
    pub fn change(&mut self, property: &str, from: &str, to: &str) {
        let property = sanitize_clip(property, Profile::Strict, MAX_VALUE, usize::MAX);
        if self.approx.iter().any(|c| c.property == property) {
            return;
        }
        if self.approx.len() >= MAX_PER_NODE {
            self.approx_over.insert(property);
            return;
        }
        self.approx.push(Change {
            property,
            from: show(from),
            to: show(to),
        });
    }

    /// A line already said for `property` is now read as `to`: a later rule (a track that hugs) changed the answer.
    /// `false` when there was none.
    pub fn retarget(&mut self, property: &str, to: &str) -> bool {
        let Some(c) = self.approx.iter_mut().find(|c| c.property == property) else {
            return false;
        };
        c.to = show(to);
        true
    }

    /// `property` was not carried.
    pub fn lose(&mut self, property: &str, value: &str, code: &str) {
        let property = sanitize_clip(property, Profile::Strict, MAX_VALUE, usize::MAX);
        if self.lost.iter().any(|l| l.property == property) {
            return;
        }
        if self.lost.len() >= MAX_PER_NODE {
            self.lost_over.insert(property);
            return;
        }
        self.lost.push(Lost {
            property,
            value: show(value),
            code: sanitize_clip(code, Profile::Strict, MAX_VALUE, usize::MAX),
        });
    }
}
