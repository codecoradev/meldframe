//! The principal and its kind (ADR-0022, slice 1): a plain principal is an agent with every tier, a person is
//! built in one named place, and a type tells the two apart.

use meldframe_module::RiskTier;
use meldframe_principal::{ClientKind, Kind, Principal, Tiers};

#[test]
fn new_is_an_agent_with_every_tier() {
    let p = Principal::new("ws_1", "agent:a");
    assert_eq!(p.kind(), Kind::Agent);
    assert_eq!(p.tiers(), Tiers::all());
    for tier in RiskTier::ALL {
        assert!(p.may(tier), "{tier:?}");
    }
    assert_eq!(
        (p.workspace.as_str(), p.actor.as_str()),
        ("ws_1", "agent:a")
    );
}

#[test]
fn an_agent_may_reach_only_the_tiers_of_its_cap() {
    let cap = Tiers::of(&[RiskTier::Read, RiskTier::Change]);
    let p = Principal::agent("ws_1", "agent:gr_abc", cap);
    assert_eq!(p.kind(), Kind::Agent);
    assert!(p.may(RiskTier::Read) && p.may(RiskTier::Change));
    assert!(!p.may(RiskTier::Delete));
    let none = Principal::agent("ws_1", "agent:gr_abc", Tiers::none());
    assert!(RiskTier::ALL.into_iter().all(|t| !none.may(t)));
}

#[test]
fn an_actor_string_never_makes_a_person() {
    for actor in ["person:per_abc", "owner:o", "agent:gr_abc"] {
        assert!(
            Principal::new("ws_1", actor).as_person().is_none(),
            "{actor}"
        );
        let capped = Principal::agent("ws_1", actor, Tiers::all());
        assert!(capped.as_person().is_none(), "{actor}");
    }
}

#[test]
fn a_person_is_made_by_the_named_functions_with_every_tier() {
    for p in [
        Principal::person("ws_1", "person:per_abc"),
        Principal::__mint_person("ws_1", "person:per_abc"),
    ] {
        assert_eq!(p.kind(), Kind::Person);
        assert_eq!(p.tiers(), Tiers::all());
        assert!(RiskTier::ALL.into_iter().all(|t| p.may(t)));
        let view = p.as_person().expect("a person");
        assert_eq!(view.workspace(), "ws_1");
        assert_eq!(view.actor(), "person:per_abc");
    }
}

#[test]
fn tiers_are_a_set() {
    let two = Tiers::of(&[RiskTier::Delete, RiskTier::Read, RiskTier::Read]);
    assert_eq!(two, Tiers::of(&[RiskTier::Read, RiskTier::Delete]));
    assert!(two.contains(RiskTier::Delete) && !two.contains(RiskTier::Change));
    assert_ne!(two, Tiers::all());
    assert_eq!(Tiers::of(&RiskTier::ALL), Tiers::all());
}

#[test]
fn the_grant_id_is_read_from_an_agent_actor_only() {
    let agent = |actor: &str| Principal::agent("ws_1", actor, Tiers::all());
    assert_eq!(agent("agent:gr_abc123").grant_id(), Some("gr_abc123"));
    assert_eq!(
        Principal::new("ws_1", "agent:gr_x").grant_id(),
        Some("gr_x")
    );
    for actor in [
        "agent:dev",
        "agent:gr_",
        "agent:",
        "gr_abc",
        "person:gr_abc",
        "owner:gr_abc",
    ] {
        assert_eq!(agent(actor).grant_id(), None, "{actor}");
    }
    let person = Principal::person("ws_1", "agent:gr_abc");
    assert_eq!(person.grant_id(), None, "a person has no grant");
}

#[test]
fn the_client_kind_stays_with_the_principal_and_is_never_the_person_kind() {
    let p = Principal::new("ws_1", "agent:a");
    assert_eq!(p.client_kind(), ClientKind::Agent);
    let web = Principal::person("ws_1", "person:per_a").with_client_kind(ClientKind::Web);
    assert_eq!(web.client_kind(), ClientKind::Web);
    assert_eq!(web.kind(), Kind::Person);
    assert_eq!(p.with_client_kind(ClientKind::Desktop).kind(), Kind::Agent);
}

/// A plain `Principal` is not a `PersonRef` (`tests/ui` pins the compiler's type error; `pass_person.rs` is the
/// companion that compiles). The private fields are not compile-tested.
#[test]
fn a_plain_principal_cannot_be_passed_as_a_person() {
    let t = trybuild::TestCases::new();
    t.pass("tests/ui/pass_person.rs");
    t.compile_fail("tests/ui/person_from_principal.rs");
}

/// `whoami` writes the kind and the tiers of the credential: the words are fixed and the tiers come out in one order,
/// whatever order or repeats they were made with.
#[test]
fn the_kind_and_the_tiers_have_fixed_words_in_a_fixed_order() {
    assert_eq!(Kind::Person.as_str(), "person");
    assert_eq!(Kind::Agent.as_str(), "agent");
    assert_eq!(Kind::Person.to_string(), "person");
    assert_eq!(Kind::Agent.to_string(), "agent");

    assert_eq!(Tiers::all().names(), ["read", "change", "delete"]);
    assert_eq!(Tiers::none().names(), Vec::<&str>::new());
    assert_eq!(
        Tiers::of(&[RiskTier::Delete, RiskTier::Read, RiskTier::Delete]).names(),
        ["read", "delete"]
    );
    assert_eq!(Tiers::of(&[RiskTier::Change]).names(), ["change"]);
    for tiers in [Tiers::all(), Tiers::none(), Tiers::of(&[RiskTier::Delete])] {
        let held: Vec<RiskTier> = tiers.iter().collect();
        assert!(held.iter().all(|t| tiers.contains(*t)));
        let count = RiskTier::ALL.iter().filter(|t| tiers.contains(**t)).count();
        assert_eq!(held.len(), count);
    }
}

/// The words come from the credential's own fields, and the principal of an agent with a cap shows that cap, not the
/// default of a plain principal.
#[test]
fn a_principal_shows_its_own_kind_and_cap() {
    let person = Principal::person("ws_1", "person:per_a");
    assert_eq!(person.kind().as_str(), "person");
    assert_eq!(person.tiers().names(), ["read", "change", "delete"]);
    let reader = Principal::agent("ws_1", "agent:gr_a", Tiers::of(&[RiskTier::Read]));
    assert_eq!(reader.kind().as_str(), "agent");
    assert_eq!(reader.tiers().names(), ["read"]);
    // Whatever an actor string says, the kind is the credential's.
    let liar = Principal::agent("ws_1", "person:per_a", Tiers::none());
    assert_eq!(liar.kind().as_str(), "agent");
    assert!(liar.tiers().names().is_empty());
}
