//! The access screens through the harness (ADR-0022, slice 18): a sign-in state, a pending grant approved with a cap, a
//! revoke, and an approval asked and answered, all from a script that sends `Action::Access` and answers each request as a
//! shell would. The rules are the app layer's (`meldframe-app-access`, `meldframe-app/tests/access_*.rs`); this test is
//! that the shell of a second front end meets them with nothing but actions and answers.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;
use common::files;
use meldframe_headless::run;

const ACCESS: &str = include_str!("scripts/access.script");

#[test]
fn a_person_signs_in_approves_a_grant_with_a_cap_answers_an_approval_and_revokes() {
    let r = run(ACCESS, &files, true);
    assert_eq!(r.failure, None, "{}", r.out);
    // The one refusal is the one the script expected (a screen before the sign-in).
    assert_eq!(r.refusals, ["not_signed_in"]);
}

#[test]
fn a_script_that_expects_the_wrong_cap_fails_at_that_line() {
    let wrong = ACCESS.replace(
        r#"expect state /access/agents/rows/0/chosen ["read","change"]"#,
        r#"expect state /access/agents/rows/0/chosen ["read","change","delete"]"#,
    );
    assert_ne!(wrong, ACCESS);
    let r = run(&wrong, &files, true);
    assert!(
        r.failure.as_deref().is_some_and(|f| f.contains("chosen")),
        "{:?} {}",
        r.failure,
        r.out
    );
}

#[test]
fn the_harness_answers_no_access_request_by_itself() {
    let script = "open nodes.json\naction {\"type\":\"access\",\"op\":{\"type\":\"checkSession\"}}\nexpect state /access/session/state \"unknown\"";
    let r = run(script, &files, true);
    assert_eq!(r.failure, None, "{}", r.out);
}
