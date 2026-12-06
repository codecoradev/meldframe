//! The closure that supplies the principal-aware policy (ADR-0022, slice 15a). Every tool route of `meldframe-http` and
//! the admission gate ask it, with the caller's principal, instead of reading a policy fixed at start: the cap of an
//! agent is worth nothing if a route never asks for it.
//!
//! The rule itself, one table, is [`Principal::policy`] in `meldframe-principal` (so the gate and every route read the
//! same one and cannot disagree). This file only builds the closures from what the registry says:
//!
//! - [`gate_policy`], the policy of the admission gate (`Approvals::gate`): the default policy of the tier of an op,
//!   read through the principal;
//! - [`tool_policy`], the policy of one registered tool for one caller, for a server check of a call;
//! - [`tool_check`], the same as a closure `Fn(&Principal) -> Policy` that a route of another crate is
//!   handed at start, so it asks the caller's principal on every call.
//!
//! A tool the registry does not know is `Deny`, for everyone and at every tier (it fails closed).
//!
//! Slice 15b adds the other half of how an agent connects, in [`Protected`] (`protected.rs`, configured by
//! `settings.rs`): `/mcp` as an OAuth protected resource, with the metadata document of RFC 9728 and the challenge of
//! its 401. Slice 15c adds the resolver of an agent's bearer token, [`BearerResolver`] (`bearer.rs`, with `admit.rs`),
//! the `Authenticator` that judges the access token against that resource and turns it into a principal, a pending
//! grant or a refusal.

mod admit;
mod bearer;
mod protected;
mod settings;

pub use bearer::{BearerResolver, Entropy, Observer};
pub use meldframe_oidc::{TierMode, TierSet};
pub use protected::{DOCUMENT_MAX_AGE_SECS, MCP_PATH, Protected, ProtectedError};
pub use settings::{OIDC_ISSUER, PUBLIC_ORIGIN, TIER_SCOPES};

use meldframe_module::{Policy, Registry, RiskTier, default_policy};
use meldframe_principal::Principal;
use std::sync::Arc;

/// What a route asks of a caller: the policy for this call of this principal. Only `Policy::Auto` lets it run.
pub type Check = Arc<dyn Fn(&Principal) -> Policy + Send + Sync>;

/// The policy of the admission gate: what the default policy of `tier` is for `who`. A person's `Ask` is `Auto`; a
/// tier outside an agent's cap is `Deny`; an agent's `Delete` stays `Ask`.
pub fn gate_policy(who: &Principal, tier: RiskTier) -> Policy {
    who.policy(tier, Some(default_policy(tier)))
}

/// The policy of the tool `tool` for `who`: the registry's policy for it read through the principal, at the tier the
/// tool is registered with. A tool the registry does not have is `Deny`.
pub fn tool_policy(registry: &Registry, who: &Principal, tool: &str) -> Policy {
    match registry.agent_tool(tool) {
        Some(t) => who.policy(t.tier, registry.policy_for(tool)),
        None => Policy::Deny,
    }
}

/// A check for the tool `tool`, built from the registry once at start: its tier and its policy are read now, and the
/// caller's principal on every call. A tool the registry does not have is a check that always says `Deny`.
pub fn tool_check(registry: &Registry, tool: &str) -> Check {
    match registry.agent_tool(tool) {
        Some(t) => {
            let (tier, policy) = (t.tier, registry.policy_for(tool));
            Arc::new(move |who: &Principal| who.policy(tier, policy))
        }
        None => Arc::new(|_: &Principal| Policy::Deny),
    }
}
