//! The index of the grants an agent's sockets are bound to (ADR-0022, slice 16a): a grant that is admitted is current,
//! one that is ended is not, the end reaches the bus, and an end that lands while the table is being read is not undone.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{
    LiveGrants, MAX_LIVE_GRANTS, NotAdmitted, RevocationBus, Revoked, SessionRef,
};
use std::sync::Arc;

const ID: &str = "gr_abcdefghijklmnopqrst";

fn index() -> LiveGrants {
    LiveGrants::new(Arc::new(RevocationBus::new()))
}

#[test]
fn an_admitted_grant_is_current_and_an_ended_one_is_not() {
    let live = index();
    let reference = LiveGrants::session(ID);
    assert!(!live.is_current(&reference), "nothing admitted it yet");
    let admitted = live.admit(ID, live.epoch()).unwrap();
    assert_eq!(admitted, reference);
    assert!(live.is_current(&reference));
    live.end(ID);
    assert!(!live.is_current(&reference));
}

#[test]
fn the_end_of_a_grant_is_on_the_bus_for_the_sockets_that_were_opened_before_it() {
    let live = index();
    let before = live.epoch();
    live.admit(ID, before).unwrap();
    live.end(ID);
    let bus = live.bus();
    assert_eq!(bus.since(before, &LiveGrants::session(ID)), Revoked::Yes);
    assert_eq!(
        bus.since(before, &LiveGrants::session("gr_zzzzzzzzzzzzzzzzzzzz")),
        Revoked::No
    );
}

#[test]
fn ending_a_grant_that_is_not_there_or_twice_is_harmless() {
    let live = index();
    live.end(ID);
    live.end(ID);
    assert!(!live.is_current(&LiveGrants::session(ID)));
}

/// The call read the table while the grant was active, the person revoked, and only then was the grant admitted: the end
/// must not be undone, or its sockets would live as long as the token.
#[test]
fn a_grant_ended_while_the_table_was_read_is_not_admitted() {
    let live = index();
    let epoch = live.epoch();
    live.end(ID);
    assert_eq!(live.admit(ID, epoch), Err(NotAdmitted::Ended));
    assert!(!live.is_current(&LiveGrants::session(ID)));
    // A call that began after the end read the table after it, so what the table said is the truth: it is admitted
    // when the caller says the table said active.
    assert!(live.admit(ID, live.epoch()).is_ok());
}

#[test]
fn when_the_bus_has_forgotten_what_was_ended_the_call_is_asked_again() {
    let live = index();
    let epoch = live.epoch();
    for n in 0..=RevocationBus::WINDOW {
        live.end(&format!("gr_other{n:015}"));
    }
    assert_eq!(live.admit(ID, epoch), Err(NotAdmitted::Unavailable));
}

#[test]
fn only_a_reference_named_for_a_grant_is_this_indexes_to_answer() {
    let live = index();
    live.admit(ID, live.epoch()).unwrap();
    let a_session = SessionRef::new("a".repeat(64));
    assert!(!LiveGrants::owns(&a_session));
    assert!(!live.is_current(&a_session));
    assert!(LiveGrants::owns(&LiveGrants::session(ID)));
    // A sign-in session is named by 64 hexadecimal digits, which a grant's reference never is.
    let name = LiveGrants::session(ID);
    assert!(!name.as_str().chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn a_full_index_admits_no_more_but_still_answers_for_what_it_holds() {
    let live = index();
    for n in 0..MAX_LIVE_GRANTS {
        live.admit(&format!("gr_{n:020}"), live.epoch()).unwrap();
    }
    assert_eq!(
        live.admit("gr_one_too_many", live.epoch()),
        Err(NotAdmitted::Unavailable)
    );
    // A grant already in is admitted again (a second token of the same grant), and the others are still current.
    assert!(live.admit(&format!("gr_{:020}", 0), live.epoch()).is_ok());
    assert!(live.is_current(&LiveGrants::session(&format!("gr_{:020}", 7))));
}
