//! The text of the fields a panel edits, kept apart from the app layer's own text so that a keystroke is told from a change made elsewhere.

use rune::TextEdit;
use std::collections::BTreeMap;
use std::fmt;

/// The text of one field: what the person is editing, and the text the app layer showed last (so that a change of the app layer's text
/// is told from a keystroke).
#[derive(Debug)]
pub struct Draft {
    pub edit: TextEdit,
    pub shown: String,
}

/// The drafts of a panel, by the key of the field.
pub type Drafts = BTreeMap<String, Draft>;

/// The edit of a field, for the view to show.
pub fn edit<'a>(drafts: &'a Drafts, key: &str) -> Option<&'a TextEdit> {
    drafts.get(key).map(|d| &d.edit)
}

/// The edit of a field, for Rune to write the keystrokes into; a field with no draft yet gets an empty one.
pub fn edit_mut<'a>(drafts: &'a mut Drafts, key: &str) -> &'a mut TextEdit {
    &mut drafts
        .entry(key.to_owned())
        .or_insert_with(|| Draft {
            edit: TextEdit::new(""),
            shown: String::new(),
        })
        .edit
}

/// The text of a field as typed now.
pub fn typed(drafts: &Drafts, key: &str) -> String {
    edit(drafts, key)
        .map(|e| e.text.clone())
        .unwrap_or_default()
}

/// Put back the text the app layer showed last: what a commit does once it is sent, so a refused text does not stay (an accepted one is
/// replaced by the app layer's own form of it at the sync).
pub fn revert(drafts: &mut Drafts, key: &str) {
    if let Some(d) = drafts.get_mut(key) {
        d.edit.replace_text(d.shown.clone());
    }
}

/// The `Debug` of a panel's host handle, which holds closures and so shows only its name.
pub fn opaque(f: &mut fmt::Formatter<'_>, name: &str) -> fmt::Result {
    f.debug_struct(name).finish_non_exhaustive()
}

/// What a panel's view state has to say about its drafts, and the access to them that follows from it: the panel names where its
/// drafts are, and the reading and the writing of one are here once.
pub trait HasDrafts {
    fn drafts(&self) -> &Drafts;
    fn drafts_mut(&mut self) -> &mut Drafts;

    /// The edit of a field, for the view to show.
    fn edit(&self, key: &str) -> Option<&TextEdit> {
        edit(self.drafts(), key)
    }

    /// The edit of a field, for Rune to write the keystrokes into.
    fn edit_mut(&mut self, key: &str) -> &mut TextEdit {
        edit_mut(self.drafts_mut(), key)
    }

    /// The text of a field as typed now.
    fn typed(&self, key: &str) -> String {
        typed(self.drafts(), key)
    }

    /// Put back the text the app layer showed last (see [`revert`]).
    fn revert(&mut self, key: &str) {
        revert(self.drafts_mut(), key);
    }
}

/// `impl Debug for $host<S>` that shows only the name, for a host handle of closures.
#[macro_export]
macro_rules! opaque_debug {
    ($host:ident) => {
        impl<S> ::std::fmt::Debug for $host<S> {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                $crate::drafts::opaque(f, stringify!($host))
            }
        }
    };
}
