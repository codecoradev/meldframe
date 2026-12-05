//! An agent's grant: the row a person confirms, and the words around it (ADR-0022).
//!
//! A grant ties one person to one OAuth client. It is created `pending` by the first valid token of the client for a
//! person who has signed in, and nothing the agent does is allowed until the person approves it and picks a cap (Read
//! only by default). A grant that is revoked stays revoked: the deny lifts only when the identity provider has
//! confirmed the revoke or the person allows the client again, and a token minted before that point never acts as a
//! later grant of the pair (`not_before_ms`). The rules that decide are in [`crate::grant_rules`]; this module is the
//! values.

use meldframe_module::RiskTier;
use meldframe_text::label;

use crate::digest::digest_type;
use crate::{GrantId, IdentityError, PersonId, Subject, WorkspaceId};

/// The longest client id in bytes (ADR-0022). A client id is public: a registered id or a metadata document URL.
pub const MAX_CLIENT_ID: usize = 2_048;
/// The longest label in characters (ADR-0022).
pub const MAX_LABEL: usize = 128;
/// How many characters of the client id a label falls back to (ADR-0022).
pub const LABEL_FALLBACK: usize = 32;
/// The most grants, pending or active, a person has (ADR-0022); one more is [`crate::Admission::Limit`].
pub const MAX_GRANTS_PER_PERSON: usize = 20;
/// The most grants, pending or active, a workspace has (ADR-0022).
pub const MAX_GRANTS_PER_WORKSPACE: usize = 100;
/// How often the time a grant was last used is written: at most once in this many milliseconds.
pub const LAST_USED_EVERY_MS: u64 = 60_000;

/// An OAuth client id: 1 to [`MAX_CLIENT_ID`] bytes of visible ASCII (the plain shape `meldframe-oidc` reads a token's
/// client as), so the id that went into a token is the id the Gatehouse revoke is asked about, to the byte.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(String);

impl ClientId {
    /// A client id, refused when it is empty, over the bound, or holds anything but the visible characters `!` to `~`.
    pub fn new(id: &str) -> Result<Self, IdentityError> {
        let visible = id.bytes().all(|b| b.is_ascii_graphic());
        if id.is_empty() || id.len() > MAX_CLIENT_ID || !visible {
            return Err(IdentityError::BadClient);
        }
        Ok(Self(id.to_owned()))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The key a grant is looked up by.
    pub fn hash(&self) -> ClientHash {
        ClientHash::of(&self.0)
    }
}

digest_type!(
    /// The SHA-256 of a client id, as 64 lower-case hexadecimal digits: the lookup key of a grant, with the person.
    ClientHash,
    true
);

/// The label a person reads for a client: the client's name when it gave one, else the first [`LABEL_FALLBACK`]
/// characters of its id, made safe and cut to [`MAX_LABEL`] characters.
pub fn grant_label(name: Option<&str>, client: &ClientId) -> String {
    let named = name.map(|n| label(n, MAX_LABEL)).unwrap_or_default();
    if named.is_empty() {
        label(client.as_str(), LABEL_FALLBACK)
    } else {
        named
    }
}

/// The risk tiers a grant may reach: a set of the three, never empty. The tiers are independent, not nested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TierCap(u8);

impl TierCap {
    fn bit(tier: RiskTier) -> u8 {
        1 << (tier as u8)
    }

    /// Read only: what a grant gets unless the person picks more.
    pub fn read_only() -> Self {
        Self(Self::bit(RiskTier::Read))
    }

    /// Exactly the tiers listed; none at all is Read only (ADR-0022: an empty set leaves Read only).
    pub fn of(tiers: &[RiskTier]) -> Self {
        let mask = tiers.iter().fold(0, |m, t| m | Self::bit(*t));
        if mask == 0 {
            Self::read_only()
        } else {
            Self(mask)
        }
    }

    /// Whether `tier` is in the cap.
    pub fn contains(self, tier: RiskTier) -> bool {
        (self.0 >> (tier as u8)) & 1 == 1
    }

    /// The tiers, from least to most risky.
    pub fn tiers(self) -> Vec<RiskTier> {
        RiskTier::ALL
            .into_iter()
            .filter(|t| self.contains(*t))
            .collect()
    }

    /// The cap as a store writes it: the lower-case names of its tiers, comma separated, least risky first.
    pub fn to_stored(self) -> String {
        let names: Vec<&str> = self.tiers().into_iter().map(RiskTier::as_str).collect();
        names.join(",")
    }

    /// A cap read back from a store. A word that is not a tier counts for nothing and an empty result is Read only
    /// (ADR-0022: a row that is not understood grants nothing extra).
    pub fn from_stored(text: &str) -> Self {
        let tiers: Vec<RiskTier> = text
            .split(',')
            .filter_map(|w| RiskTier::ALL.into_iter().find(|t| t.as_str() == w))
            .collect();
        Self::of(&tiers)
    }
}

impl Default for TierCap {
    fn default() -> Self {
        Self::read_only()
    }
}

/// Where a grant is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrantState {
    /// Made by the first token of a client; every call is refused until the person approves it.
    Pending,
    /// Approved: a call is allowed within the cap.
    Active,
    /// Ended. It never lives again; a new grant is a new row.
    Revoked,
}

impl GrantState {
    /// Every state, in the order of the enum.
    pub const ALL: [GrantState; 3] = [GrantState::Pending, GrantState::Active, GrantState::Revoked];

    /// The stable lower-case word of the state, as a store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            GrantState::Pending => "pending",
            GrantState::Active => "active",
            GrantState::Revoked => "revoked",
        }
    }

    /// Whether the state takes the one live slot of a (person, client) pair: pending and active do.
    pub fn is_live(self) -> bool {
        !matches!(self, GrantState::Revoked)
    }
}

/// Why a grant was revoked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RevokeReason {
    /// The person revoked an approved grant.
    Revoked,
    /// The person denied a pending grant. No call is made to the identity provider, and the deny stays for the pair
    /// until the person allows the client again.
    Denied,
    /// The person was disabled.
    PersonDisabled,
}

impl RevokeReason {
    /// Every reason, in the order of the enum.
    pub const ALL: [RevokeReason; 3] = [
        RevokeReason::Revoked,
        RevokeReason::Denied,
        RevokeReason::PersonDisabled,
    ];

    /// The stable lower-case word of the reason, as a store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            RevokeReason::Revoked => "revoked",
            RevokeReason::Denied => "denied",
            RevokeReason::PersonDisabled => "person_disabled",
        }
    }
}

/// Where the revoke at the identity provider stands. It decides when the deny of a pair may lift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdpRevoke {
    /// No call is owed: the grant is not revoked, or it was a pending one that was denied.
    None,
    /// A call is owed and waits for its time (`next_attempt_ms`).
    Queued,
    /// The provider answered that it revoked: the refresh tokens are gone, at `confirmed_ms`.
    Confirmed,
    /// The calls went on for a day and none confirmed. The person may force another.
    Failed,
    /// The person allowed the client again, so a late call would revoke the new grant's refresh tokens.
    Cancelled,
}

impl IdpRevoke {
    /// Every state, in the order of the enum.
    pub const ALL: [IdpRevoke; 5] = [
        IdpRevoke::None,
        IdpRevoke::Queued,
        IdpRevoke::Confirmed,
        IdpRevoke::Failed,
        IdpRevoke::Cancelled,
    ];

    /// The stable lower-case word of the state, as a store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            IdpRevoke::None => "none",
            IdpRevoke::Queued => "queued",
            IdpRevoke::Confirmed => "confirmed",
            IdpRevoke::Failed => "failed",
            IdpRevoke::Cancelled => "cancelled",
        }
    }
}

/// A grant. Times are milliseconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// The id; the actor of the agent is `agent:<id>`.
    pub id: GrantId,
    /// The person the agent acts for.
    pub person: PersonId,
    /// The workspace of the person.
    pub workspace: WorkspaceId,
    /// The OAuth client, in full: the identity provider's revoke needs it in plain text.
    pub client: ClientId,
    /// What the person reads for the client, at most [`MAX_LABEL`] characters, never empty.
    pub label: String,
    /// Where the grant is.
    pub state: GrantState,
    /// What it may reach.
    pub cap: TierCap,
    /// When the first token made it.
    pub created_ms: u64,
    /// When a call last used it, written at most once in [`LAST_USED_EVERY_MS`].
    pub last_used_ms: Option<u64>,
    /// When it was revoked.
    pub revoked_ms: Option<u64>,
    /// Why it was revoked.
    pub revoke_reason: Option<RevokeReason>,
    /// When the provider answered that it had revoked the client's tokens.
    pub confirmed_ms: Option<u64>,
    /// Where the revoke at the provider stands.
    pub idp_revoke: IdpRevoke,
    /// How many calls to the provider were made.
    pub attempts: u32,
    /// When the next call is due, while one is [`IdpRevoke::Queued`].
    pub next_attempt_ms: Option<u64>,
    /// A token whose `iat` is at or before this (plus the leeway) never acts as this grant of the pair, whichever row
    /// is newest. `None` for a first grant with no earlier revoke.
    pub not_before_ms: Option<u64>,
}

impl Grant {
    /// The grant a token of `client` makes for `person` in `workspace` at `now`: pending, Read only, never used, with no
    /// revoke and no call to the provider, the label of the ticket and the bound it inherits. The one place a grant
    /// is built, so that every adapter makes the same row.
    pub fn new_pending(
        ticket: &GrantTicket,
        client: &ClientId,
        person: &PersonId,
        workspace: WorkspaceId,
        not_before_ms: Option<u64>,
        now: u64,
    ) -> Self {
        Grant {
            id: ticket.id.clone(),
            person: person.clone(),
            workspace,
            client: client.clone(),
            label: grant_label(ticket.name.as_deref(), client),
            state: GrantState::Pending,
            cap: TierCap::read_only(),
            created_ms: now,
            last_used_ms: None,
            revoked_ms: None,
            revoke_reason: None,
            confirmed_ms: None,
            idp_revoke: IdpRevoke::None,
            attempts: 0,
            next_attempt_ms: None,
            not_before_ms,
        }
    }

    /// The actor of the agent that connected with the grant.
    pub fn actor(&self) -> String {
        self.id.actor()
    }

    /// The key the grant is found by with its person.
    pub fn client_hash(&self) -> ClientHash {
        self.client.hash()
    }
}

/// A token as the grant table reads it: whose it is, the client, and when it was issued. The caller has verified it
/// (`meldframe-oidc`); `iat_ms` is its whole-second `iat` times 1,000.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenClaim {
    /// The issuer and the `sub` of the token.
    pub subject: Subject,
    /// The client the token was issued to.
    pub client: ClientId,
    /// When it was issued, in milliseconds.
    pub iat_ms: u64,
}

/// What a store needs to make a grant if the token calls for one: its id, from the caller's entropy, and the name the
/// client gave itself, if it gave one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantTicket {
    /// The id the grant takes if one is made.
    pub id: GrantId,
    /// The client's own name, made safe and cut when the grant is made.
    pub name: Option<String>,
}

/// What the grant table says of a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// The grant is active and the token is later than its bound: the call goes on as `agent:<id>` within the cap.
    Active(Grant),
    /// The grant waits for the person: `grant_pending`. `created` is true when this token made it.
    Pending {
        /// The pending grant.
        grant: Grant,
        /// Whether this very call made it.
        created: bool,
    },
    /// The pair is denied (`grant_revoked`, no challenge): the grant is the newest of the pair, or the one whose bound
    /// the token is not later than.
    Revoked(Grant),
    /// The subject is no person here: an agent path never makes one (`grant_requires_sign_in`).
    RequiresSignIn,
    /// The person is disabled.
    Disabled,
    /// A new pending grant would pass [`MAX_GRANTS_PER_PERSON`] or [`MAX_GRANTS_PER_WORKSPACE`] (`grant_limit`).
    Limit,
}

/// A call to the identity provider's revoke that is due: `{user_sub, client_id}` and which grant it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeJob {
    /// The grant the answer is recorded on.
    pub grant: GrantId,
    /// The person's subject at the provider.
    pub subject: Subject,
    /// The client whose tokens to revoke.
    pub client: ClientId,
    /// How many calls were made before this one.
    pub attempts: u32,
    /// When it was due.
    pub due_ms: u64,
}

/// What the provider answered to a revoke. The only answer that lifts the deny is [`RevokeAnswer::Confirmed`]; a
/// `revoked: false`, a 4xx, no answer and an outage are all [`RevokeAnswer::NotConfirmed`], because the provider's
/// revoke is idempotent and `false` cannot be told from a failure (ADR-0022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeAnswer {
    /// `revoked: true`.
    Confirmed,
    /// Anything else.
    NotConfirmed,
}
