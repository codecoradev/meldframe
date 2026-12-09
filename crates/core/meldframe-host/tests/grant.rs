//! ADR-0022, slice 16a2: the call log says whose agent a call was, by the id of the grant and nothing else of the
//! credential. A person, a development token and an actor that only looks like a grant have none.

use meldframe_host::Refusal;
use meldframe_host::calls::{CallEntry, CallLog, Decision, MemoryCallLog};
use meldframe_module::{Policy, RiskTier};
use meldframe_principal::{Principal, Tiers};

/// A grant id of the shape the identity store makes: `gr_` and 20 base32 characters.
const GRANT: &str = "gr_abcdefghijklmnopqrst";

fn agent(actor: &str) -> Principal {
    Principal::agent("ws_1", actor, Tiers::all())
}

fn call(who: &Principal) -> CallEntry {
    CallEntry::new(1, who, "get_tree", "f1", Some(RiskTier::Read), Ok(()))
}

#[test]
fn an_agent_call_carries_the_id_of_its_grant() {
    let entry = call(&agent(&format!("agent:{GRANT}")));
    assert_eq!(entry.grant_id.as_deref(), Some(GRANT));
    assert_eq!(entry.actor, format!("agent:{GRANT}"));
}

#[test]
fn a_person_and_a_development_agent_carry_none() {
    let person = Principal::person("ws_1", "person:per_a");
    assert_eq!(call(&person).grant_id, None);
    // A person whose actor is spelled like a grant's is still a person: the kind decides.
    let spelled = Principal::person("ws_1", format!("agent:{GRANT}"));
    assert_eq!(call(&spelled).grant_id, None);
    assert_eq!(call(&agent("agent:dev")).grant_id, None);
    assert_eq!(call(&Principal::new("ws_1", "agent:claude")).grant_id, None);
}

#[test]
fn an_id_that_is_not_of_the_shape_of_a_grant_id_is_not_kept() {
    // The column of the stored log refuses anything else, so a row would be lost: the entry never holds it.
    for actor in [
        "agent:gr_x",
        "agent:gr_ABCDEFGHIJKLMNOPQRST",
        "agent:gr_abcdefghijklmnopqrs",
        "agent:gr_abcdefghijklmnopqrstu",
        "agent:gr_abcdefghijklmnopqrs1",
        "agent:gr_abcdefghijklmnopqrs\n",
        "agent:gr_abcdefghijklmnopqrst:x",
    ] {
        assert_eq!(call(&agent(actor)).grant_id, None, "{actor:?}");
    }
}

#[test]
fn every_way_to_make_an_entry_reads_the_grant_the_same_way() {
    let who = agent(&format!("agent:{GRANT}"));
    let by_code = CallEntry::with_code(2, &who, "whoami", "f1", None, Some("forbidden"));
    assert_eq!(by_code.grant_id.as_deref(), Some(GRANT));
    let refused = Refusal::Forbidden {
        tier: RiskTier::Delete,
        policy: Policy::Deny,
    };
    let by_refusal = CallEntry::new(3, &who, "apply_commands", "f1", None, Err(Some(&refused)));
    assert_eq!(
        (by_refusal.grant_id.as_deref(), by_refusal.decision),
        (Some(GRANT), Some(Decision::Deny)),
        "a refused call is logged with the grant, as the code says"
    );
    let owner = Principal::person("ws_1", "person:per_a");
    let answer = CallEntry::approval_decision(4, &owner, "f1", true);
    assert_eq!(answer.grant_id, None, "the owner's answer is a person's");
}

#[test]
fn the_memory_log_hands_the_grant_back() {
    let mut log = MemoryCallLog::with_capacity(4);
    log.record(call(&agent(&format!("agent:{GRANT}"))));
    log.record(call(&Principal::person("ws_1", "person:per_a")));
    let got = log.recent(10);
    assert_eq!(got[0].grant_id.as_deref(), Some(GRANT));
    assert_eq!(got[1].grant_id, None);
}

#[test]
fn a_long_actor_is_cut_and_is_no_grant_id() {
    // The actor is cut at 128 characters; a grant id is 23 and cannot be cut, so a longer one is no grant id.
    let long = format!("agent:{GRANT}{}", "a".repeat(200));
    let entry = call(&agent(&long));
    assert_eq!(entry.grant_id, None);
    assert_eq!(entry.actor.chars().count(), 128);
}
