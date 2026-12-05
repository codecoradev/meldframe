//! The ids of people and workspaces, made from injected entropy, and the actor of a person.

use meldframe_text::{AGENT_PREFIX, PERSON_PREFIX};

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
/// The characters after the prefix: 20 of 5 bits are 100 bits.
const BODY: usize = 20;
/// The bytes of entropy one id takes: 100 bits, rounded up to whole bytes.
pub const ID_ENTROPY: usize = 13;

/// An id was not of the shape `<prefix>` and 20 lowercase base32 characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadId;

impl std::fmt::Display for BadId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "is not an id of the expected shape")
    }
}

impl std::error::Error for BadId {}

/// `prefix` and the first 100 bits of `bytes` as 20 base32 characters.
fn mint(prefix: &str, bytes: &[u8; ID_ENTROPY]) -> String {
    let mut out = String::with_capacity(prefix.len() + BODY);
    out.push_str(prefix);
    let (mut acc, mut bits) = (0u32, 0u32);
    for byte in bytes {
        acc = (acc << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 && out.len() < prefix.len() + BODY {
            bits -= 5;
            out.push(char::from(ALPHABET[((acc >> bits) & 31) as usize]));
        }
        acc &= (1 << bits) - 1;
    }
    out
}

fn is_id(prefix: &str, s: &str) -> bool {
    s.strip_prefix(prefix)
        .is_some_and(|body| body.len() == BODY && body.bytes().all(|b| ALPHABET.contains(&b)))
}

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// The id of these bytes.
            pub fn from_entropy(bytes: &[u8; ID_ENTROPY]) -> Self {
                Self(mint($prefix, bytes))
            }

            /// A stored or received id, refused unless it has exactly the shape this crate makes.
            pub fn parse(s: &str) -> Result<Self, BadId> {
                if is_id($prefix, s) { Ok(Self(s.to_owned())) } else { Err(BadId) }
            }

            /// The id as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

id_type!(
    /// The id of a person: `per_` and 20 base32 characters. It holds nothing about the person.
    PersonId,
    "per_"
);
id_type!(
    /// The id of a workspace: `ws_` and 20 base32 characters.
    WorkspaceId,
    "ws_"
);

id_type!(
    /// The id of an agent grant: `gr_` and 20 base32 characters. One grant is one actor, `agent:<id>`, and one lane
    /// (ADR-0022); the id of a revoked grant is never reused.
    GrantId,
    "gr_"
);

impl GrantId {
    /// The actor string of the agent that connected with the grant: `agent:<id>`.
    pub fn actor(&self) -> String {
        format!("{AGENT_PREFIX}{}", self.0)
    }

    /// The grant an actor string names, if it is exactly `agent:<id>` with an id of this crate's shape. For display
    /// only, as [`PersonId::from_actor`] is: the kind of a caller comes from its credential.
    pub fn from_actor(actor: &str) -> Option<Self> {
        actor
            .strip_prefix(AGENT_PREFIX)
            .and_then(|id| Self::parse(id).ok())
    }
}

impl PersonId {
    /// The actor string of the person: `person:<id>`. Derived from the id alone, never from the email or the subject.
    pub fn actor(&self) -> String {
        format!("{PERSON_PREFIX}{}", self.0)
    }

    /// The person an actor string names, if it is exactly `person:<id>` with an id of this crate's shape.
    /// For display only: a string that reads `person:<id>` proves nothing about who is acting, the kind comes from the
    /// credential.
    pub fn from_actor(actor: &str) -> Option<Self> {
        actor
            .strip_prefix(PERSON_PREFIX)
            .and_then(|id| Self::parse(id).ok())
    }

    /// The first four characters after the prefix, which a name shown in place of a missing one carries.
    pub(crate) fn short(&self) -> &str {
        &self.0["per_".len().."per_".len() + 4]
    }
}

/// The two ids a first sign-in may use, made by the caller from its own entropy so that this crate has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewIds {
    /// The id of the person if one is created.
    pub person: PersonId,
    /// The id of the personal workspace if one is created.
    pub workspace: WorkspaceId,
}

impl NewIds {
    /// Both ids from `2 * ID_ENTROPY` bytes, the first half for the person and the second for the workspace.
    pub fn from_entropy(bytes: &[u8; 2 * ID_ENTROPY]) -> Self {
        let (person, workspace) = bytes.split_at(ID_ENTROPY);
        Self {
            person: PersonId::from_entropy(person.try_into().expect("the first half")),
            workspace: WorkspaceId::from_entropy(workspace.try_into().expect("the second half")),
        }
    }
}
