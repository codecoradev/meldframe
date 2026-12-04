//! Which development tokens are people (ADR-0022, slice 14): the list of `MELDFRAME_REVIEWERS` parsed, and what
//! `DevTokens::with_persons` makes of it. A development token has no sign-in cookie to say what it is, so the
//! configuration says it, and only by naming the actor exactly; everything else stays an agent, whatever it is called.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{
    AuthError, Authenticator, Credential, DevPersons, DevTokens, MAX_PERSONS, PersonsError,
};
use meldframe_module::{Policy, RiskTier};
use meldframe_principal::{ClientKind, Kind, Principal};
use std::future::Future;
use std::task::{Context, Poll, Waker};

const BEA: &str = "tok-bea-00000-abcdef";
const AGENT: &str = "tok-agent-000-abcdef";
const CLAUDE: &str = "tok-claude-00-abcdef";
const SHOUT: &str = "tok-shout-000-abcdef";
const PERSON_X: &str = "tok-personx-0-abcdef";
const TWIN: &str = "tok-twin-0000-abcdef";

/// The table of ADR-0021's actors, as one set of development tokens: a person's name, the agents, and the names that
/// a prefix rule would misjudge.
fn tokens() -> DevTokens {
    let spec = format!(
        "{BEA}:ws_1:user:bea,{AGENT}:ws_1:agent:alpha,{CLAUDE}:ws_1:claude,{SHOUT}:ws_1:Agent:x,{PERSON_X}:ws_1:person:x,{TWIN}:ws_2:user:bea"
    );
    DevTokens::parse(&spec).unwrap()
}

fn now<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    match f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("the future was not ready"),
    }
}

fn who(t: &DevTokens, token: &str) -> Principal {
    now(t.authenticate(Credential::bearer(token)))
        .expect("a known token")
        .into_principal()
}

fn persons(spec: &str) -> DevPersons {
    DevPersons::parse(spec).unwrap()
}

// The list.

#[test]
fn entries_are_trimmed_and_empty_ones_ignored() {
    let p = persons(" user:bea ,, agent:dev,  ,\t");
    assert_eq!(p.len(), 2);
    assert!(p.contains("user:bea") && p.contains("agent:dev"));
}

#[test]
fn the_match_is_exact_and_case_sensitive_on_the_whole_string() {
    let p = persons("agent:x,user:bea");
    for no in [
        "Agent:x",
        "agent:",
        "agent:xx",
        "user:be",
        "x",
        "",
        "user:bea ",
        "person:x",
    ] {
        assert!(!p.contains(no), "{no:?} is not listed");
    }
}

#[test]
fn nothing_listed_means_nobody() {
    for spec in ["", "   ", ",,, ,"] {
        let p = persons(spec);
        assert!(
            p.is_empty() && !p.contains("agent:dev") && !p.contains(""),
            "{spec:?}"
        );
    }
    assert_eq!(DevPersons::default(), persons(""));
}

#[test]
fn a_bad_entry_is_an_error_and_is_not_dropped_or_repeated() {
    let long = "a".repeat(129);
    for spec in [
        "user:bea,bad\u{200B}actor",
        "ok,x\u{7}y",
        "ok,\u{202E}evil",
        long.as_str(),
    ] {
        let e: PersonsError = DevPersons::parse(spec).unwrap_err();
        let said = e.to_string();
        assert!(said.contains("not an actor"), "{said}");
        assert!(
            !said.contains("evil") && !said.contains("aaa") && !said.contains("bad"),
            "no entry is echoed: {said}"
        );
    }
    assert!(DevPersons::parse(&"a".repeat(128)).is_ok());
    // The position of the bad entry is said, counting only the entries that are not empty.
    let e = DevPersons::parse("a,,b,\u{7}").unwrap_err().to_string();
    assert!(e.contains("entry 3 "), "{e}");
}

#[test]
fn more_than_the_most_entries_is_an_error() {
    let n = |k: usize| {
        (0..k)
            .map(|i| format!("agent:{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(MAX_PERSONS, 32);
    assert_eq!(persons(&n(MAX_PERSONS)).len(), MAX_PERSONS);
    let e = DevPersons::parse(&n(MAX_PERSONS + 1)).unwrap_err();
    assert!(e.to_string().contains("32"), "{e}");
    // Empty entries do not count toward the limit.
    assert!(DevPersons::parse(&format!("{},,,", n(MAX_PERSONS))).is_ok());
}

// The tokens.

#[test]
fn with_no_list_every_development_token_is_an_agent() {
    let t = tokens().with_persons(&DevPersons::default());
    assert_eq!(t.person_count(), 0);
    for token in [BEA, AGENT, CLAUDE, SHOUT, PERSON_X, TWIN] {
        let p = who(&t, token);
        assert_eq!(p.kind(), Kind::Agent, "{token}");
        assert!(p.as_person().is_none(), "{token}");
    }
    // The same as a table that was never given a list: nothing changes by asking.
    for token in [BEA, AGENT] {
        assert_eq!(who(&tokens(), token), who(&t, token));
    }
}

#[test]
fn only_the_listed_actor_is_a_person_and_every_other_row_of_the_table_is_an_agent() {
    let t = tokens().with_persons(&persons("user:bea"));
    // Two tokens carry the actor `user:bea`, in two workspaces: both are people, and nothing else is.
    assert_eq!(t.person_count(), 2);
    for (token, person) in [
        (BEA, true),
        (TWIN, true),
        (AGENT, false),
        (CLAUDE, false),
        (SHOUT, false),
        (PERSON_X, false),
    ] {
        let p = who(&t, token);
        assert_eq!(p.kind() == Kind::Person, person, "{token}");
        assert_eq!(p.as_person().is_some(), person, "{token}");
    }
}

#[test]
fn a_name_that_looks_like_a_person_is_not_one_and_an_agent_name_can_be_listed() {
    // `person:x` is an agent unless the list names it, and `agent:alpha` is a person when the list names it.
    let t = tokens().with_persons(&persons("agent:alpha"));
    assert_eq!(who(&t, AGENT).kind(), Kind::Person);
    for token in [PERSON_X, BEA, TWIN, CLAUDE, SHOUT] {
        assert_eq!(who(&t, token).kind(), Kind::Agent, "{token}");
    }
    let t = tokens().with_persons(&persons("person:x"));
    assert_eq!(who(&t, PERSON_X).kind(), Kind::Person);
    assert_eq!(t.person_count(), 1);
}

#[test]
fn the_near_misses_of_a_listed_actor_stay_agents() {
    // Case, a prefix, a longer name and white space are not the listed actor.
    let t = tokens().with_persons(&persons("agent:x,user:be,claud"));
    assert_eq!(t.person_count(), 0);
    let t = tokens().with_persons(&persons("agent:x"));
    assert_eq!(who(&t, SHOUT).kind(), Kind::Agent, "Agent:x is not agent:x");
}

#[test]
fn a_person_keeps_the_workspace_the_actor_and_every_tier_and_loses_no_grant_rule() {
    let t = tokens().with_persons(&persons("user:bea"));
    let p = who(&t, BEA);
    assert_eq!(
        (p.workspace.as_str(), p.actor.as_str()),
        ("ws_1", "user:bea")
    );
    assert_eq!(who(&t, TWIN).workspace, "ws_2");
    for tier in RiskTier::ALL {
        assert!(p.may(tier), "{tier:?}");
    }
    // A development token is no grant: `agent:gr_` naming is read for an agent only, and a person has no grant id.
    assert_eq!(p.grant_id(), None);
    // The rule of slice 15a: a person's `Ask` is `Auto`, an agent's is not.
    assert_eq!(p.policy(RiskTier::Delete, Some(Policy::Ask)), Policy::Auto);
    let agent = who(&t, AGENT);
    assert_eq!(
        agent.policy(RiskTier::Delete, Some(Policy::Ask)),
        Policy::Ask
    );
}

#[test]
fn a_listed_actor_that_no_token_has_changes_nothing_and_is_counted_as_nobody() {
    let t = tokens().with_persons(&persons("user:nobody,agent:ghost"));
    assert_eq!(t.person_count(), 0);
    assert_eq!(who(&t, BEA).kind(), Kind::Agent);
}

#[test]
fn two_tokens_of_one_listed_actor_are_both_people() {
    let spec = format!("{BEA}:ws_1:user:bea,{AGENT}:ws_1:user:bea");
    let t = DevTokens::parse(&spec)
        .unwrap()
        .with_persons(&persons("user:bea"));
    assert_eq!(t.person_count(), 2);
}

#[test]
fn the_client_kind_of_a_token_is_kept_in_either_order_of_the_two_settings() {
    let kinds = format!("{BEA}=desktop,{AGENT}=web");
    let persons_first = tokens()
        .with_persons(&persons("user:bea,agent:alpha"))
        .with_kinds(&kinds)
        .unwrap();
    let kinds_first = tokens()
        .with_kinds(&kinds)
        .unwrap()
        .with_persons(&persons("user:bea,agent:alpha"));
    for t in [&persons_first, &kinds_first] {
        let p = who(t, BEA);
        assert_eq!(
            (p.kind(), p.client_kind()),
            (Kind::Person, ClientKind::Desktop)
        );
        let a = who(t, AGENT);
        assert_eq!((a.kind(), a.client_kind()), (Kind::Person, ClientKind::Web));
        // A token with neither a client kind nor a place in the list keeps the defaults.
        let c = who(t, CLAUDE);
        assert_eq!(
            (c.kind(), c.client_kind()),
            (Kind::Agent, ClientKind::Agent)
        );
    }
    assert_eq!(who(&persons_first, BEA), who(&kinds_first, BEA));
}

#[test]
fn an_unknown_token_is_still_unauthenticated_and_a_cookie_is_not_a_bearer() {
    let t = tokens().with_persons(&persons("user:bea"));
    let missing = now(t.authenticate(Credential::bearer("tok-nobody-0000-abcdef")));
    assert!(matches!(missing, Err(AuthError::Unauthenticated)));
    let cookie = now(t.authenticate(Credential::cookie("user:bea")));
    assert!(matches!(cookie, Err(AuthError::Unauthenticated)));
}

#[test]
fn a_principal_built_the_default_way_is_an_agent_so_the_list_is_the_only_way_to_a_person() {
    // `Principal::new`, which every call site of the gate keeps, builds an agent with every tier.
    let p = Principal::new("ws_1", "user:bea");
    assert_eq!(p.kind(), Kind::Agent);
    let t = DevTokens::parse(&format!("{BEA}:ws_1:user:bea")).unwrap();
    assert_eq!(
        who(&t, BEA),
        p,
        "an unlisted development token is exactly that"
    );
}
