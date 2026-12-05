//! The contract cases for the life of a grant: made pending by a token, approved with a cap, denied, revoked, and the
//! caps of a person (ADR-0022).

use meldframe_module::RiskTier;

use super::fixtures::{HOUR, T0, admit, approved, claim, client, pending, person, subject, ticket};
use crate::{
    Admission, GrantId, GrantState, GrantTicket, IdentityError, IdentityStore, IdpRevoke,
    LAST_USED_EVERY_MS, MAX_GRANTS_PER_PERSON, RevokeAnswer, RevokeReason, TierCap, TokenClaim,
};

/// A token whose subject is no person here is told to sign in: an agent path never makes a person. Nothing is written.
pub fn a_token_of_a_subject_with_no_person_requires_sign_in(store: &mut impl IdentityStore) {
    let nobody = TokenClaim {
        subject: subject("ghost"),
        client: client("client-a"),
        iat_ms: T0,
    };
    assert_eq!(
        store.admit_token(&nobody, &ticket(1), T0),
        Ok(Admission::RequiresSignIn)
    );
    assert_eq!(store.grant(&ticket(1).id), Ok(None));
}

/// A person who is disabled has no token admitted and no grant made.
pub fn a_token_of_a_disabled_person_is_refused(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    store.disable(&who.person.id, T0).unwrap();
    assert_eq!(
        store.admit_token(&claim(&who, "client-a", T0 + 1), &ticket(1), T0 + 1),
        Ok(Admission::Disabled)
    );
    assert_eq!(store.grants_of(&who.person.id), Ok(vec![]));
}

/// The first token of a client makes a pending grant in the person's workspace with Read only, no bound and nothing
/// used; it reads back by id and in the person's list, and the actor of its agent is `agent:<id>`.
pub fn the_first_token_of_a_client_makes_a_pending_grant(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let made = pending(store, &who, "client-a", T0, 1);
    assert_eq!(made.id, ticket(1).id);
    assert_eq!(made.person, who.person.id);
    assert_eq!(made.workspace, who.workspace);
    assert_eq!(made.client, client("client-a"));
    assert_eq!(made.label, "client-a");
    assert_eq!(made.state, GrantState::Pending);
    assert_eq!(made.cap, TierCap::read_only());
    assert_eq!(made.created_ms, T0);
    assert_eq!(
        (
            made.last_used_ms,
            made.revoked_ms,
            made.revoke_reason,
            made.confirmed_ms
        ),
        (None, None, None, None)
    );
    assert_eq!(
        (
            made.idp_revoke,
            made.attempts,
            made.next_attempt_ms,
            made.not_before_ms
        ),
        (IdpRevoke::None, 0, None, None)
    );
    assert_eq!(made.actor(), format!("agent:{}", made.id.as_str()));
    assert_eq!(store.grant(&made.id), Ok(Some(made.clone())));
    assert_eq!(store.grants_of(&who.person.id), Ok(vec![made]));
}

/// The label is the client's name made safe and cut, else the start of the client id; a name that is empty once made
/// safe falls back to the id.
pub fn the_label_is_the_clients_name_made_safe_or_the_start_of_its_id(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let named = |name: Option<&str>, n: u8| GrantTicket {
        id: ticket(n).id,
        name: name.map(str::to_owned),
    };
    let long = "c".repeat(100);
    let cases = [
        (Some("My\u{202e} Agent\u{200b}"), "client-1", "My Agent"),
        (Some(" \u{200b} "), "client-2", "client-2"),
        (None, long.as_str(), &long[..32]),
    ];
    for (n, (name, id, label)) in cases.into_iter().enumerate() {
        let n = u8::try_from(n).unwrap() + 1;
        let verdict = store.admit_token(&claim(&who, id, T0), &named(name, n), T0);
        let Ok(Admission::Pending { grant, .. }) = verdict else {
            panic!("a new grant: {verdict:?}");
        };
        assert_eq!(grant.label, label);
    }
    let huge = "x".repeat(1_000);
    let verdict = store.admit_token(&claim(&who, "client-4", T0), &named(Some(&huge), 4), T0);
    let Ok(Admission::Pending { grant, .. }) = verdict else {
        panic!("a new grant: {verdict:?}");
    };
    assert_eq!(grant.label.chars().count(), crate::MAX_LABEL);
}

/// A later token of the same client, whatever its `iat`, finds the pending grant and makes no new row or id.
pub fn a_later_token_of_the_client_finds_the_pending_grant_and_makes_no_new_row(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let first = pending(store, &who, "client-a", T0, 1);
    for (iat, now) in [(T0 + 1, T0 + 1), (T0 - HOUR, T0 + 2), (T0 + HOUR, T0 + 3)] {
        let verdict = admit(store, &who, "client-a", iat, now, 2);
        assert_eq!(
            verdict,
            Admission::Pending {
                grant: first.clone(),
                created: false
            }
        );
    }
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 1);
    assert_eq!(store.grant(&ticket(2).id), Ok(None));
}

/// Two clients are two pairs, two grants and two lanes.
pub fn two_clients_are_two_grants(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let a = pending(store, &who, "client-a", T0, 1);
    let b = pending(store, &who, "client-b", T0, 2);
    assert_ne!(a.id, b.id);
    store
        .approve_grant(&who.person.id, &a.id, TierCap::read_only(), T0)
        .unwrap();
    assert_eq!(
        store.grant(&b.id).unwrap().unwrap().state,
        GrantState::Pending
    );
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 2);
}

/// Two people with the same client have their own grants: one's approval says nothing of the other's.
pub fn the_same_client_for_two_people_is_two_grants(store: &mut impl IdentityStore) {
    let (a, b) = (person(store, 1), person(store, 2));
    let ga = approved(store, &a, "client-a", T0, 1);
    let gb = pending(store, &b, "client-a", T0, 2);
    assert_ne!(ga.id, gb.id);
    assert_eq!(gb.person, b.person.id);
    assert_eq!(gb.workspace, b.workspace);
    assert!(matches!(
        admit(store, &b, "client-a", T0 + 1, T0 + 1, 3),
        Admission::Pending { created: false, .. }
    ));
}

/// A grant id that is taken is refused for a different client and nothing is written for it.
pub fn a_ticket_id_that_is_taken_is_refused_and_writes_nothing(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    pending(store, &who, "client-a", T0, 1);
    assert_eq!(
        store.admit_token(&claim(&who, "client-b", T0), &ticket(1), T0),
        Err(IdentityError::IdTaken)
    );
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 1);
}

/// Approving makes the grant active with the cap the person chose (Read only when none), with no bound for a first
/// grant, and the next token is admitted with its last use written.
pub fn approving_makes_the_grant_active_with_the_chosen_cap(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let first = pending(store, &who, "client-a", T0, 1);
    let cap = TierCap::of(&[RiskTier::Read, RiskTier::Change]);
    let on = store
        .approve_grant(&who.person.id, &first.id, cap, T0 + 5)
        .unwrap();
    assert_eq!(
        (on.state, on.cap, on.not_before_ms),
        (GrantState::Active, cap, None)
    );
    assert!(on.cap.contains(RiskTier::Change) && !on.cap.contains(RiskTier::Delete));
    assert_eq!(store.grant(&on.id), Ok(Some(on.clone())));
    // Every token of the first grant is admitted, older ones too: there is no bound without an earlier revoke.
    for iat in [T0 - HOUR, T0, T0 + HOUR] {
        let Admission::Active(g) = admit(store, &who, "client-a", iat, T0 + 6, 9) else {
            panic!("an active grant admits the token");
        };
        assert_eq!((g.id.clone(), g.cap), (on.id.clone(), cap));
    }
    // The default of a cap is Read only, and an empty choice is too.
    let second = pending(store, &who, "client-b", T0, 2);
    let none = store
        .approve_grant(&who.person.id, &second.id, TierCap::of(&[]), T0 + 5)
        .unwrap();
    assert_eq!(none.cap, TierCap::read_only());
}

/// A grant is the business of its person: another person's call, or an id that is not there, is `UnknownGrant` for every
/// act, and nothing changes.
pub fn another_persons_grant_is_unknown_for_every_act(store: &mut impl IdentityStore) {
    let (a, b) = (person(store, 1), person(store, 2));
    let mine = pending(store, &a, "client-a", T0, 1);
    let cap = TierCap::read_only();
    let gone = GrantId::from_entropy(&[99; 13]);
    for id in [&mine.id, &gone] {
        let unknown = Err(IdentityError::UnknownGrant);
        assert_eq!(store.approve_grant(&b.person.id, id, cap, T0 + 1), unknown);
        assert_eq!(store.deny_grant(&b.person.id, id, T0 + 1), unknown);
        assert_eq!(store.revoke_grant(&b.person.id, id, T0 + 1), unknown);
        assert_eq!(store.retry_revoke(&b.person.id, id, T0 + 1), unknown);
        assert_eq!(
            store.allow_again(&b.person.id, id, cap, &ticket(5), T0 + 1),
            unknown
        );
    }
    assert_eq!(store.grant(&mine.id), Ok(Some(mine)));
    assert_eq!(store.grant(&gone), Ok(None));
    assert_eq!(store.grants_of(&b.person.id), Ok(vec![]));
}

/// A grant in the wrong state for an act is refused with the state it is in.
pub fn a_grant_in_the_wrong_state_is_refused_with_its_state(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let cap = TierCap::read_only();
    let pend = pending(store, &who, "client-p", T0, 1);
    let act = approved(store, &who, "client-a", T0, 2);
    let rev = approved(store, &who, "client-r", T0, 3);
    store.revoke_grant(&who.person.id, &rev.id, T0 + 1).unwrap();
    let p = &who.person.id;
    let wrong = |s| Err(IdentityError::WrongState(s));
    assert_eq!(
        store.approve_grant(p, &act.id, cap, T0 + 2),
        wrong(GrantState::Active)
    );
    assert_eq!(
        store.approve_grant(p, &rev.id, cap, T0 + 2),
        wrong(GrantState::Revoked)
    );
    assert_eq!(
        store.deny_grant(p, &act.id, T0 + 2),
        wrong(GrantState::Active)
    );
    assert_eq!(
        store.deny_grant(p, &rev.id, T0 + 2),
        wrong(GrantState::Revoked)
    );
    assert_eq!(
        store.revoke_grant(p, &pend.id, T0 + 2),
        wrong(GrantState::Pending)
    );
    assert_eq!(store.grant(&pend.id), Ok(Some(pend)));
}

/// An active grant writes its last use on the first token and then at most once in a minute, at `>=`; a clock that went
/// back writes nothing.
pub fn an_active_grant_writes_its_last_use_at_most_once_a_minute(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let made = approved(store, &who, "client-a", T0, 1);
    let used = |store: &dyn IdentityStore| store.grant(&made.id).unwrap().unwrap().last_used_ms;
    assert_eq!(used(store), None);
    admit(store, &who, "client-a", T0, T0 + 10, 9);
    assert_eq!(used(store), Some(T0 + 10));
    admit(
        store,
        &who,
        "client-a",
        T0,
        T0 + 10 + LAST_USED_EVERY_MS - 1,
        9,
    );
    assert_eq!(used(store), Some(T0 + 10));
    admit(store, &who, "client-a", T0, T0 + 10 + LAST_USED_EVERY_MS, 9);
    assert_eq!(used(store), Some(T0 + 10 + LAST_USED_EVERY_MS));
    admit(store, &who, "client-a", T0, T0 + 5, 9);
    assert_eq!(used(store), Some(T0 + 10 + LAST_USED_EVERY_MS));
}

/// Denying a pending grant revokes it as denied: no call to the provider is owed, no new row is made, and the pair
/// stays denied for every later token, however late, until the person allows the client again.
pub fn denying_a_pending_grant_owes_no_call_and_the_pair_stays_denied(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let made = pending(store, &who, "client-a", T0, 1);
    let denied = store.deny_grant(&who.person.id, &made.id, T0 + 5).unwrap();
    assert_eq!(denied.state, GrantState::Revoked);
    assert_eq!(denied.revoke_reason, Some(RevokeReason::Denied));
    assert_eq!(denied.revoked_ms, Some(T0 + 5));
    assert_eq!(
        (denied.idp_revoke, denied.next_attempt_ms),
        (IdpRevoke::None, None)
    );
    assert_eq!(store.due_revokes(T0 + 100 * HOUR, 10), Ok(vec![]));
    for (iat, now) in [
        (T0 + 6, T0 + 6),
        (T0 + HOUR, T0 + HOUR),
        (T0 + 100 * HOUR, T0 + 100 * HOUR),
    ] {
        assert_eq!(
            admit(store, &who, "client-a", iat, now, 2),
            Admission::Revoked(denied.clone())
        );
    }
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 1);
    // A confirmation that nobody asked for lifts nothing: the grant owes no call.
    let late = store
        .record_revoke(&made.id, RevokeAnswer::Confirmed, T0 + 7)
        .unwrap();
    assert_eq!(late, denied);
    assert!(matches!(
        admit(store, &who, "client-a", T0 + 8 * HOUR, T0 + 8 * HOUR, 3),
        Admission::Revoked(_)
    ));
}

/// Disabling a person revokes every grant that was pending or active: an approved one owes the call to the provider, a
/// pending one owes none, and one that was revoked already is not named. Nothing is approved for a disabled person.
pub fn disabling_a_person_revokes_their_live_grants(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let pend = pending(store, &who, "client-p", T0, 1);
    let act = approved(store, &who, "client-a", T0, 2);
    let old = approved(store, &who, "client-o", T0, 3);
    store.revoke_grant(&who.person.id, &old.id, T0 + 1).unwrap();
    let done = store.disable(&who.person.id, T0 + 10).unwrap();
    assert_eq!(done.grants, vec![pend.id.clone(), act.id.clone()]);
    let pend = store.grant(&pend.id).unwrap().unwrap();
    assert_eq!(pend.state, GrantState::Revoked);
    assert_eq!(pend.revoke_reason, Some(RevokeReason::PersonDisabled));
    assert_eq!(
        (pend.idp_revoke, pend.revoked_ms),
        (IdpRevoke::None, Some(T0 + 10))
    );
    let act = store.grant(&act.id).unwrap().unwrap();
    assert_eq!(act.revoke_reason, Some(RevokeReason::PersonDisabled));
    assert_eq!(
        (act.idp_revoke, act.next_attempt_ms),
        (IdpRevoke::Queued, Some(T0 + 10))
    );
    let old = store.grant(&old.id).unwrap().unwrap();
    assert_eq!(
        (old.revoke_reason, old.revoked_ms),
        (Some(RevokeReason::Revoked), Some(T0 + 1))
    );
    let owed: Vec<GrantId> = store
        .due_revokes(T0 + 10, 10)
        .unwrap()
        .into_iter()
        .map(|j| j.grant)
        .collect();
    assert!(owed.contains(&act.id) && owed.contains(&old.id) && !owed.contains(&pend.id));
    assert_eq!(
        store.approve_grant(&who.person.id, &pend.id, TierCap::read_only(), T0 + 11),
        Err(IdentityError::Disabled)
    );
}

/// A person has at most 20 live grants: the 21st new client is a limit and writes nothing, a token of a grant that
/// exists is still answered at the cap, and a deny or a revoke frees a slot.
pub fn a_person_has_at_most_twenty_live_grants(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let mut made = Vec::new();
    for n in 0..MAX_GRANTS_PER_PERSON {
        let n = u8::try_from(n).unwrap();
        made.push(pending(store, &who, &format!("client-{n}"), T0, n + 1));
    }
    let over = store.admit_token(&claim(&who, "client-over", T0), &ticket(50), T0);
    assert_eq!(over, Ok(Admission::Limit));
    assert_eq!(store.grant(&ticket(50).id), Ok(None));
    assert_eq!(
        store.grants_of(&who.person.id).unwrap().len(),
        MAX_GRANTS_PER_PERSON
    );
    assert!(matches!(
        admit(store, &who, "client-3", T0 + 1, T0 + 1, 60),
        Admission::Pending { created: false, .. }
    ));
    // A deny frees one slot, and a revoke of an approved grant frees another.
    store
        .deny_grant(&who.person.id, &made[0].id, T0 + 2)
        .unwrap();
    let fresh = pending(store, &who, "client-over", T0 + 3, 50);
    assert_eq!(fresh.state, GrantState::Pending);
    assert_eq!(
        store.admit_token(&claim(&who, "client-over-2", T0), &ticket(51), T0 + 4),
        Ok(Admission::Limit)
    );
    store
        .approve_grant(&who.person.id, &made[1].id, TierCap::read_only(), T0 + 5)
        .unwrap();
    store
        .revoke_grant(&who.person.id, &made[1].id, T0 + 6)
        .unwrap();
    pending(store, &who, "client-over-2", T0 + 7, 51);
    // Another person has a count of their own.
    let other = person(store, 2);
    pending(store, &other, "client-0", T0, 70);
}

/// The first token after a denied grant of another client is unaffected: the deny belongs to its pair.
pub fn a_deny_belongs_to_its_pair(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let a = pending(store, &who, "client-a", T0, 1);
    store.deny_grant(&who.person.id, &a.id, T0 + 1).unwrap();
    let other = pending(store, &who, "client-b", T0 + 2, 2);
    assert_eq!(other.state, GrantState::Pending);
    assert_eq!(
        store
            .grants_of(&who.person.id)
            .unwrap()
            .iter()
            .map(|g| g.state)
            .collect::<Vec<_>>(),
        vec![GrantState::Revoked, GrantState::Pending]
    );
}
