//! Who a call is for: the workspace, the actor, the kind of credential and the risk tiers it may reach
//! (ADR-0022).
//!
//! This crate is portable: no IO, no clock, no async runtime. It holds the one type every gate and every
//! transport takes, [`Principal`], and the rule that matters most about it: **the kind is decided by the kind of
//! credential and nothing else**. A valid sign-in cookie is a [`Kind::Person`]; anything else is an
//! [`Kind::Agent`], so a principal that nobody marked fails closed. Never an actor string, a claim the caller
//! chose or a request field decides it.
//!
//! The fields that decide are private, so no struct literal outside this crate builds one. A person is built in
//! one place with a distinctive name, [`Principal::__mint_person`] (cargo feature `mint`; `meldframe-auth` calls it
//! once it has verified a cookie), and [`Principal::person`] exists only under `test-support`, which test crates
//! enable as a dev-dependency. That is a convention with machine checks and not a seal: cargo's feature unification
//! turns a feature on for every crate of a build. [`PersonRef`] is the type a function that only a person may
//! call takes: `as_person` is the only way to one, so the check is in the signature.

use meldframe_module::{Policy, RiskTier};
use std::fmt;

/// Web, desktop or agent: how an actor connects, not who the actor is (U12). Not [`Kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientKind {
    Web,
    Desktop,
    Agent,
}

impl ClientKind {
    /// Every kind, in the order the settings list them.
    pub const ALL: [ClientKind; 3] = [ClientKind::Web, ClientKind::Desktop, ClientKind::Agent];

    /// The lower-case name used in settings, in `whoami` and in a refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            ClientKind::Web => "web",
            ClientKind::Desktop => "desktop",
            ClientKind::Agent => "agent",
        }
    }

    /// The kind named `name` (exact, lower case), or `None`.
    pub fn parse(name: &str) -> Option<ClientKind> {
        ClientKind::ALL.into_iter().find(|k| k.as_str() == name)
    }
}

impl fmt::Display for ClientKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What kind of credential a principal came from: a signed-in person or an agent's grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Person,
    Agent,
}

impl Kind {
    /// The lower-case name written in `whoami`: `person` or `agent`.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Person => "person",
            Kind::Agent => "agent",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The risk tiers a credential may reach: all three for a person, the grant's cap for an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tiers(u8);

impl Tiers {
    fn bit(tier: RiskTier) -> u8 {
        1 << (tier as u8)
    }

    /// Every tier.
    pub fn all() -> Self {
        Self::of(&RiskTier::ALL)
    }

    /// No tier: not even a read.
    pub fn none() -> Self {
        Tiers(0)
    }

    /// Exactly the tiers listed.
    pub fn of(tiers: &[RiskTier]) -> Self {
        Tiers(tiers.iter().fold(0, |mask, t| mask | Self::bit(*t)))
    }

    /// True when `tier` is one of them.
    pub fn contains(self, tier: RiskTier) -> bool {
        self.0 & Self::bit(tier) != 0
    }

    /// The tiers held, from the least risky to the most (Read, Change, Delete), each once.
    pub fn iter(self) -> impl Iterator<Item = RiskTier> {
        RiskTier::ALL.into_iter().filter(move |t| self.contains(*t))
    }

    /// The names of the tiers held, in the order of [`Tiers::iter`] (`read`, `change`, `delete`): what `whoami` lists.
    pub fn names(self) -> Vec<&'static str> {
        self.iter().map(RiskTier::as_str).collect()
    }
}

/// Who submits: the actor and the workspace it acts in. Workspace identity comes from here, never from the op
/// (ADR-0006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    pub workspace: String,
    pub actor: String,
    kind: Kind,
    tiers: Tiers,
    client: ClientKind,
}

impl Principal {
    fn build(workspace: String, actor: String, kind: Kind, tiers: Tiers) -> Self {
        Principal {
            workspace,
            actor,
            kind,
            tiers,
            client: ClientKind::Agent,
        }
    }

    /// An [`Kind::Agent`] with every tier: anything not marked otherwise by the credential fails closed.
    pub fn new(workspace: impl Into<String>, actor: impl Into<String>) -> Self {
        Self::agent(workspace, actor, Tiers::all())
    }

    /// An [`Kind::Agent`] that may reach only the tiers of its grant's cap.
    pub fn agent(workspace: impl Into<String>, actor: impl Into<String>, tiers: Tiers) -> Self {
        Self::build(workspace.into(), actor.into(), Kind::Agent, tiers)
    }

    /// A [`Kind::Person`] with every tier. Only the code that has verified a sign-in cookie calls this
    /// (`meldframe-auth`); the name is meant to be found by a search. `scripts/ci/principal-mint.sh` fails the build
    /// when it appears anywhere but this crate, a test file and `meldframe-auth`, and when a manifest enables `mint`
    /// outside `meldframe-auth`; it is a check, not a seal (ADR-0022).
    #[cfg(feature = "mint")]
    #[doc(hidden)]
    pub fn __mint_person(workspace: impl Into<String>, actor: impl Into<String>) -> Self {
        Self::build(workspace.into(), actor.into(), Kind::Person, Tiers::all())
    }

    /// A person for a test: the wrapper of [`Principal::__mint_person`] that test crates use.
    #[cfg(feature = "test-support")]
    pub fn person(workspace: impl Into<String>, actor: impl Into<String>) -> Self {
        Self::__mint_person(workspace, actor)
    }

    /// The same principal with the kind of its client. Only an authenticator calls this: the kind is never read
    /// from the request.
    pub fn with_client_kind(mut self, kind: ClientKind) -> Self {
        self.client = kind;
        self
    }

    /// The kind of client the credential belongs to.
    pub fn client_kind(&self) -> ClientKind {
        self.client
    }

    /// Whether the credential is a person's or an agent's.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The tiers the credential may reach.
    pub fn tiers(&self) -> Tiers {
        self.tiers
    }

    /// True when the credential may reach `tier`.
    pub fn may(&self, tier: RiskTier) -> bool {
        self.tiers.contains(tier)
    }

    /// What the gate does with a call of `tier` from this principal, given `registry`, the policy the registry has
    /// for the tool or the tier (`None`: it cannot be read, or the tool is not registered). The one rule every tool
    /// route and the gate itself read (ADR-0022, slice 15a), so they cannot disagree:
    ///
    /// - a policy that cannot be read is `Deny`, for everyone (the call fails closed);
    /// - a tier outside the credential's cap is `Deny`, for everyone (a person reaches every tier, so this binds an
    ///   agent);
    /// - otherwise a person's `Ask` is `Auto` (a person is not asked about their own call, and the editor has
    ///   undo), while `Auto` and `Deny` stay as the registry says, and an agent gets the registry's policy as it
    ///   is, `Ask` included.
    pub fn policy(&self, tier: RiskTier, registry: Option<Policy>) -> Policy {
        let Some(base) = registry else {
            return Policy::Deny;
        };
        if !self.may(tier) {
            return Policy::Deny;
        }
        match (self.kind, base) {
            (Kind::Person, Policy::Ask) => Policy::Auto,
            (_, base) => base,
        }
    }

    /// A view that says this principal is a person, or `None` for an agent.
    pub fn as_person(&self) -> Option<PersonRef<'_>> {
        (self.kind == Kind::Person).then_some(PersonRef { principal: self })
    }

    /// The id of the grant an agent connected with, for the call log: the `gr_...` of an actor `agent:gr_...`.
    /// `None` for a person and for an agent that has no grant (a development token). This reads a naming convention
    /// of the actor, which comes from the credential: it proves no grant, and it does not check the length or the
    /// characters of the id, so a caller that shows it makes it safe first.
    pub fn grant_id(&self) -> Option<&str> {
        if self.kind != Kind::Agent {
            return None;
        }
        let id = self.actor.strip_prefix("agent:")?;
        id.strip_prefix("gr_").filter(|rest| !rest.is_empty())?;
        Some(id)
    }
}

/// A borrowed view of a principal that is a person. `Principal::as_person` is the only way to one, so a function
/// that takes a `PersonRef` cannot be called with an agent, and a plain `Principal` does not compile there.
#[derive(Debug, Clone, Copy)]
pub struct PersonRef<'a> {
    principal: &'a Principal,
}

impl<'a> PersonRef<'a> {
    /// The workspace the person acts in.
    pub fn workspace(&self) -> &'a str {
        &self.principal.workspace
    }

    /// The person's actor.
    pub fn actor(&self) -> &'a str {
        &self.principal.actor
    }

    /// The principal this view was made from, for a caller that records who acted (the call log). It is the same
    /// principal `as_person` was asked of, and giving it back makes no `PersonRef` from anything else.
    pub fn principal(&self) -> &'a Principal {
        self.principal
    }
}
