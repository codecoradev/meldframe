//! The principal-aware policy (ADR-0022, slice 15a): what the gate does with a call of a tier from a person or from
//! an agent with a cap, given the registry's policy. The whole table is written out, and a few cases are named.

use meldframe_module::{Policy, RiskTier};
use meldframe_principal::{ClientKind, Kind, Principal, Tiers};

const TIERS: [RiskTier; 3] = [RiskTier::Read, RiskTier::Change, RiskTier::Delete];

const REGISTRY: [Option<Policy>; 4] = [
    Some(Policy::Auto),
    Some(Policy::Ask),
    Some(Policy::Deny),
    None,
];

/// Every cap an agent may hold: the eight subsets of the three tiers.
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

/// The answer written the other way round from the implementation: by the case, not by the steps.
fn expected(kind: Kind, in_cap: bool, registry: Option<Policy>) -> Policy {
    match (kind, in_cap, registry) {
        (_, _, None) => Policy::Deny,
        (_, false, Some(_)) => Policy::Deny,
        (_, true, Some(Policy::Deny)) => Policy::Deny,
        (_, true, Some(Policy::Auto)) => Policy::Auto,
        (Kind::Person, true, Some(Policy::Ask)) => Policy::Auto,
        (Kind::Agent, true, Some(Policy::Ask)) => Policy::Ask,
    }
}

#[test]
fn the_whole_table_for_an_agent_with_every_cap() {
    let mut rows = 0;
    for cap in caps() {
        let agent = Principal::agent("ws_1", "agent:gr_abc", cap);
        for tier in TIERS {
            for registry in REGISTRY {
                let want = expected(Kind::Agent, cap.contains(tier), registry);
                assert_eq!(
                    agent.policy(tier, registry),
                    want,
                    "agent, cap {cap:?}, tier {tier:?}, registry {registry:?}"
                );
                rows += 1;
            }
        }
    }
    assert_eq!(rows, 8 * 3 * 4);
}

#[test]
fn the_whole_table_for_a_person() {
    let person = Principal::person("ws_1", "person:per_abc");
    let mut rows = 0;
    for tier in TIERS {
        for registry in REGISTRY {
            assert_eq!(
                person.policy(tier, registry),
                expected(Kind::Person, true, registry),
                "person, tier {tier:?}, registry {registry:?}"
            );
            rows += 1;
        }
    }
    assert_eq!(rows, 12);
}

#[test]
fn a_persons_ask_is_auto_at_every_tier() {
    let person = Principal::person("ws_1", "person:per_abc");
    for tier in TIERS {
        assert_eq!(person.policy(tier, Some(Policy::Ask)), Policy::Auto);
    }
}

#[test]
fn an_agents_ask_stays_ask_inside_its_cap() {
    let agent = Principal::agent("ws_1", "agent:gr_abc", Tiers::of(&[RiskTier::Delete]));
    assert_eq!(
        agent.policy(RiskTier::Delete, Some(Policy::Ask)),
        Policy::Ask
    );
    // Outside the cap it is refused, not asked.
    assert_eq!(
        agent.policy(RiskTier::Change, Some(Policy::Ask)),
        Policy::Deny
    );
}

#[test]
fn a_deny_stays_a_deny_for_a_person() {
    let person = Principal::person("ws_1", "person:per_abc");
    for tier in TIERS {
        assert_eq!(person.policy(tier, Some(Policy::Deny)), Policy::Deny);
    }
}

#[test]
fn a_policy_that_cannot_be_read_is_deny_for_everyone() {
    let person = Principal::person("ws_1", "person:per_abc");
    let all = Principal::new("ws_1", "agent:a");
    for tier in TIERS {
        assert_eq!(person.policy(tier, None), Policy::Deny);
        assert_eq!(all.policy(tier, None), Policy::Deny);
    }
}

#[test]
fn a_read_capped_agent_is_refused_every_write_tier_whatever_the_registry_says() {
    let agent = Principal::agent("ws_1", "agent:gr_abc", Tiers::of(&[RiskTier::Read]));
    for registry in REGISTRY {
        assert_eq!(agent.policy(RiskTier::Change, registry), Policy::Deny);
        assert_eq!(agent.policy(RiskTier::Delete, registry), Policy::Deny);
    }
    assert_eq!(
        agent.policy(RiskTier::Read, Some(Policy::Auto)),
        Policy::Auto
    );
}

#[test]
fn an_agent_with_no_tier_is_refused_even_a_read() {
    let agent = Principal::agent("ws_1", "agent:gr_abc", Tiers::none());
    for tier in TIERS {
        for registry in REGISTRY {
            assert_eq!(agent.policy(tier, registry), Policy::Deny);
        }
    }
}

#[test]
fn the_kind_comes_from_the_credential_and_never_from_the_actor() {
    // An actor that looks like a person's is still an agent: its Ask stays an Ask.
    for actor in ["person:per_abc", "owner:o", "agent:dev"] {
        let p = Principal::new("ws_1", actor);
        assert_eq!(p.policy(RiskTier::Delete, Some(Policy::Ask)), Policy::Ask);
    }
}

#[test]
fn the_client_kind_changes_nothing() {
    for client in ClientKind::ALL {
        let a = Principal::new("ws_1", "agent:a").with_client_kind(client);
        let p = Principal::person("ws_1", "person:per_a").with_client_kind(client);
        assert_eq!(a.policy(RiskTier::Delete, Some(Policy::Ask)), Policy::Ask);
        assert_eq!(p.policy(RiskTier::Delete, Some(Policy::Ask)), Policy::Auto);
    }
}
