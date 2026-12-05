//! The one reading of the stable words a store keeps for the enums of this crate, so that each `parse` is the inverse of
//! its `as_str` by the same rule and no store has a reading of its own.

use crate::{EndReason, GrantState, IdpRevoke, RevokeReason};

/// `parse` for an enum that lists its members in `ALL` and names each with `as_str`.
macro_rules! parse_by_word {
    ($($ty:ident),+) => {$(
        impl $ty {
            /// The member a store's word names: the inverse of `as_str`, and `None` for any other text.
            pub fn parse(word: &str) -> Option<Self> {
                Self::ALL.into_iter().find(|member| member.as_str() == word)
            }
        }
    )+};
}

parse_by_word!(EndReason, GrantState, IdpRevoke, RevokeReason);
