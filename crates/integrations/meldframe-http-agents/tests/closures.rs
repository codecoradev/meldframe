//! The closures a route is handed (ADR-0022, slice 15a): the gate's policy and the per-tool checks, read through the
//! caller's principal. The rule itself is `Principal::policy` (its table is in `meldframe-principal`); here the
//! closures are held to it for every kind, cap and tier, and a tool the registry does not know is held to `Deny`.

use meldframe_http_agents::{gate_policy, tool_check, tool_policy};
use meldframe_module::{Module, Policy, Registrar, Registry, RiskTier, default_policy};
use meldframe_principal::{Principal, Tiers};

const TIERS: [RiskTier; 3] = [RiskTier::Read, RiskTier::Change, RiskTier::Delete];

struct Tools;

impl Module for Tools {
    fn name(&self) -> &'static str {
        "tools"
    }

    fn register(&self, r: &mut Registrar) {
        r.agent_tool("reads", "A read.", RiskTier::Read);
        r.agent_tool("changes", "A change.", RiskTier::Change);
        r.agent_tool("deletes", "A risky one.", RiskTier::Delete);
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.register(&Tools).unwrap();
    r
}

fn name(tier: RiskTier) -> &'static str {
    match tier {
        RiskTier::Read => "reads",
        RiskTier::Change => "changes",
        RiskTier::Delete => "deletes",
    }
}

fn caps() -> Vec<Tiers> {
    (0u8..8)
        .map(|mask| {
            let held: Vec<RiskTier> = TIERS
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, t)| *t)
                .collect();
            Tiers::of(&held)
        })
        .collect()
}

fn person() -> Principal {
    Principal::person("ws", "user:bea")
}

fn agent(cap: Tiers) -> Principal {
    Principal::agent("ws", "agent:x", cap)
}

#[test]
fn the_gate_gives_a_person_auto_for_every_tier() {
    for tier in TIERS {
        assert_eq!(gate_policy(&person(), tier), Policy::Auto, "{tier:?}");
    }
}

#[test]
fn the_gate_gives_an_agent_the_default_policy_inside_its_cap_and_deny_outside() {
    for cap in caps() {
        let who = agent(cap);
        for tier in TIERS {
            let want = if cap.contains(tier) {
                default_policy(tier)
            } else {
                Policy::Deny
            };
            assert_eq!(gate_policy(&who, tier), want, "{tier:?}");
        }
    }
    // The case that matters most: an agent with every tier still asks for a delete.
    assert_eq!(
        gate_policy(&agent(Tiers::all()), RiskTier::Delete),
        Policy::Ask
    );
}

#[test]
fn a_tool_policy_reads_the_registry_through_the_principal() {
    let r = registry();
    for tier in TIERS {
        // A person: the registry's Ask is Auto.
        assert_eq!(tool_policy(&r, &person(), name(tier)), Policy::Auto);
        for cap in caps() {
            let want = if cap.contains(tier) {
                default_policy(tier)
            } else {
                Policy::Deny
            };
            assert_eq!(
                tool_policy(&r, &agent(cap), name(tier)),
                want,
                "{tier:?} for a cap that {} it",
                if cap.contains(tier) { "holds" } else { "lacks" }
            );
        }
    }
}

#[test]
fn a_tool_the_registry_does_not_know_is_deny_for_everyone() {
    let r = registry();
    for who in [person(), agent(Tiers::all()), agent(Tiers::none())] {
        assert_eq!(tool_policy(&r, &who, "nope"), Policy::Deny);
        assert_eq!(tool_check(&r, "nope")(&who), Policy::Deny);
    }
    // The name of a tool is matched whole: a prefix or a different case is not that tool.
    assert_eq!(tool_policy(&r, &person(), "read"), Policy::Deny);
    assert_eq!(tool_policy(&r, &person(), "Reads"), Policy::Deny);
    assert_eq!(tool_policy(&r, &person(), ""), Policy::Deny);
}

#[test]
fn a_tool_check_is_the_tool_policy_asked_on_every_call() {
    let r = registry();
    for tier in TIERS {
        let one = tool_check(&r, name(tier));
        assert_eq!(one(&person()), Policy::Auto);
        for cap in caps() {
            let who = agent(cap);
            assert_eq!(one(&who), tool_policy(&r, &who, name(tier)));
        }
    }
}

#[test]
fn the_default_principal_of_an_agent_holds_every_tier() {
    // `Principal::new` is an agent with every tier: a route that read the cap would give it the registry's policy.
    let who = Principal::new("ws", "agent:y");
    for tier in TIERS {
        assert_eq!(gate_policy(&who, tier), default_policy(tier));
    }
}
