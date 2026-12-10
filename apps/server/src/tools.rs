//! The tool check of a write call: a known tool whose policy is `Auto` for this caller (the registry's policy read
//! through the caller's principal, ADR-0022 slice 15a: a person's `Ask` is `Auto`, a tier outside an agent's cap is
//! `Deny`), and no op above the tier of the tool.

use meldframe_host::rooms::TreeFacts;
use meldframe_host::{Op, Principal, Refusal};
use meldframe_module::{Policy, Registry, RiskTier};

/// The tool is known and its policy is `Auto` for `who`; returns its tier. A tool that fails is refused with the
/// highest tier among `ops` (the tool's own tier when the tool is known). The policy is the registry's read through
/// the caller's principal (`meldframe_http_agents::tool_policy`): `Deny` when the registry's policy cannot be read or
/// the tool's tier is outside the caller's cap, `Ask` for an agent whose registry policy is `Ask`, and a person's `Ask`
/// is `Auto`.
fn tool_tier(
    registry: &Registry,
    who: &Principal,
    tool: &str,
    highest: Option<RiskTier>,
) -> Result<RiskTier, Refusal> {
    // The tools of the file list are not op writes: they run through their own routes and MCP tools, never through a room.
    let Some(tool_tier) = registry
        .agent_tool(tool)
        .map(|t| t.tier)
        .filter(|_| !is_file_tool(tool))
    else {
        return Err(forbidden(highest.unwrap_or(RiskTier::Read), Policy::Deny));
    };
    match meldframe_http_agents::tool_policy(registry, who, tool) {
        Policy::Auto => Ok(tool_tier),
        policy => Err(forbidden(tool_tier, policy)),
    }
}

/// One of the four tools of the file list (ADR-0029). Without the cargo feature `files` there are none.
#[cfg(feature = "files")]
fn is_file_tool(tool: &str) -> bool {
    use meldframe_http::files::{CREATE_TOOL, DELETE_TOOL, LIST_TOOL, RENAME_TOOL};
    [LIST_TOOL, CREATE_TOOL, RENAME_TOOL, DELETE_TOOL].contains(&tool)
}

#[cfg(not(feature = "files"))]
fn is_file_tool(_tool: &str) -> bool {
    false
}

fn highest_tier<'a>(ops: &'a [Op], tier: impl Fn(&'a Op) -> RiskTier) -> Option<RiskTier> {
    ops.iter().map(tier).max_by_key(|t| rank(*t))
}

/// Before any room is opened: known tool, `Auto` policy. Without the tree a delete cannot be told small,
/// so the cap on op tiers waits for [`check_tool`].
pub(crate) fn known_auto_tool(
    registry: &Registry,
    who: &Principal,
    tool: &str,
    ops: &[Op],
) -> Result<(), Refusal> {
    tool_tier(registry, who, tool, highest_tier(ops, Op::tier)).map(|_| ())
}

/// The whole tool check: as above, and no op above the tool's tier, with the tree to tell small deletes. A Delete op
/// of a Change tool is let on to the gate when it may ask (`ask`: the only op of the call, and the node exists): the gate says Ask for it, and
/// the approval path (E2.4) then asks the owner; any other op above the tier is still denied here.
pub(crate) fn check_tool(
    registry: &Registry,
    who: &Principal,
    tool: &str,
    ops: &[Op],
    facts: &TreeFacts<'_>,
    ask: bool,
) -> Result<(), Refusal> {
    let highest = highest_tier(ops, |op| op.tier_with(facts));
    let tier = tool_tier(registry, who, tool, highest)?;
    match highest.filter(|t| rank(*t) > rank(tier)) {
        Some(RiskTier::Delete) if ask && tier == RiskTier::Change => Ok(()),
        Some(op_tier) => Err(forbidden(op_tier, Policy::Deny)),
        None => Ok(()),
    }
}

fn rank(tier: RiskTier) -> u8 {
    match tier {
        RiskTier::Read => 0,
        RiskTier::Change => 1,
        RiskTier::Delete => 2,
    }
}

fn forbidden(tier: RiskTier, policy: Policy) -> Refusal {
    Refusal::Forbidden { tier, policy }
}
