//! What a tool route asks about the caller (ADR-0022, slice 15a): the principal-aware check that replaces the policy
//! fixed at start.

use meldframe_host::Principal;
use meldframe_module::{Policy, RiskTier};
use std::sync::Arc;

/// The policy for one call of one tool, given the caller's principal. Only `Policy::Auto` lets the call run; `Ask`
/// and `Deny` refuse it as `forbidden`. The server builds it from the registry (`meldframe-http-agents`), so a person
/// reads an `Ask` as `Auto`, an agent gets the registry's policy only for the tiers of its cap, and a policy that
/// cannot be read is `Deny`; every route asks it with the principal of the call, never one fixed at start.
pub type Check = Arc<dyn Fn(&Principal) -> Policy + Send + Sync>;

/// A check for one call of `tier` whose registry policy is `registry` (`None`: not readable, which is `Deny`). The rule
/// is [`Principal::policy`]; the server builds its checks with `meldframe_http_agents::tool_check`, and a test or an
/// embedder that has no registry here.
pub fn check_of(tier: RiskTier, registry: Option<Policy>) -> Check {
    Arc::new(move |who: &Principal| who.policy(tier, registry))
}

/// The check every route starts with when nobody says otherwise: the default policy of `tier` (Read and Change are
/// `Auto`), read through the principal.
pub fn standard(tier: RiskTier) -> Check {
    check_of(tier, Some(meldframe_module::default_policy(tier)))
}
