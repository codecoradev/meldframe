//! The contract cases for the deny of a pair: the four scenarios of ADR-0022 slice 7b at the domain level, and what Allow
//! again does (ADR-0022).

use meldframe_module::RiskTier;

use super::fixtures::{HOUR, MINUTE, T0, admit, approved, claim, client, pending, person, ticket};
use crate::{
    Admission, GrantId, GrantState, IdentityError, IdentityStore, IdpRevoke, MAX_GRANTS_PER_PERSON,
    PersonId, RevokeAnswer, SignedIn, TierCap,
};

/// An approved grant of `client_id` made at `T0` and revoked at `revoked`.
fn revoked_grant(
    store: &mut impl IdentityStore,
    who: &SignedIn,
    client_id: &str,
    revoked: u64,
) -> GrantId {
    let made = approved(store, who, client_id, T0, 1);
    store
        .revoke_grant(&who.person.id, &made.id, revoked)
        .unwrap();
    made.id
}

/// How many grants of the pair are pending or active: never more than one.
fn live_rows(store: &impl IdentityStore, who: &PersonId, client_id: &str) -> usize {
    store
        .grants_of(who)
        .unwrap()
        .iter()
        .filter(|g| g.client == client(client_id) && g.state.is_live())
        .count()
}

fn refused_as(verdict: &Admission, id: &GrantId) -> bool {
    matches!(verdict, Admission::Revoked(g) if &g.id == id)
}

/// Scenario "revoke, Gatehouse 4xx, refresh, still refused": the provider does not confirm, an agent's refresh mints
/// tokens with later `iat`, and every one is refused for the grant that was revoked, at any time, with no new grant.
pub fn revoke_then_a_provider_error_then_a_refresh_is_still_refused(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let revoked = T0 + HOUR;
    let a = revoked_grant(store, &who, "client-a", revoked);
    store
        .record_revoke(&a, RevokeAnswer::NotConfirmed, revoked)
        .unwrap();
    for (iat, now) in [
        (revoked + 5_000, revoked + 5_000),
        (revoked + HOUR, revoked + HOUR),
    ] {
        assert!(refused_as(&admit(store, &who, "client-a", iat, now, 2), &a));
    }
    // The provider fails again, and again; the deny stays.
    store
        .record_revoke(&a, RevokeAnswer::NotConfirmed, revoked + 6_000)
        .unwrap();
    let later = revoked + 30 * HOUR;
    assert!(refused_as(
        &admit(store, &who, "client-a", later, later, 3),
        &a
    ));
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 1);
    assert_eq!(live_rows(store, &who.person.id, "client-a"), 0);
}

/// Scenario "refresh at T0+5 s, confirm at T1, still refused": a token a refresh minted just after the revoke, while the
/// provider was down, is no new consent when the provider confirms at T1; a token must be later than the confirmation
/// plus the leeway of 60 seconds, to the millisecond.
pub fn a_refresh_minted_before_the_confirmation_is_refused_after_it(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let revoked = T0 + HOUR;
    let a = revoked_grant(store, &who, "client-a", revoked);
    let refreshed = revoked + 5_000;
    assert!(refused_as(
        &admit(store, &who, "client-a", refreshed, refreshed, 2),
        &a
    ));
    let confirmed = revoked + HOUR;
    let done = store
        .record_revoke(&a, RevokeAnswer::Confirmed, confirmed)
        .unwrap();
    assert_eq!(done.confirmed_ms, Some(confirmed));
    // The token of T0+5 s is still good until it expires and still refused, and so is anything up to the leeway.
    for iat in [
        refreshed,
        confirmed - 1,
        confirmed,
        confirmed + MINUTE - 1,
        confirmed + MINUTE,
    ] {
        let verdict = admit(store, &who, "client-a", iat, confirmed + 1, 2);
        assert!(refused_as(&verdict, &a), "iat {iat}: {verdict:?}");
    }
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 1);
    // One millisecond past the leeway the token is a new consent: a pending grant that inherits the confirmation.
    let Admission::Pending { grant, created } = admit(
        store,
        &who,
        "client-a",
        confirmed + MINUTE + 1,
        confirmed + MINUTE + 1,
        2,
    ) else {
        panic!("a new consent makes a pending grant");
    };
    assert!(created);
    assert_eq!(
        (grant.state, grant.not_before_ms),
        (GrantState::Pending, Some(confirmed))
    );
    assert_eq!(live_rows(store, &who.person.id, "client-a"), 1);
}

/// Scenario "X, Y, approve B, X refused": a token X from before the revoke is never admitted as a later grant of the
/// pair. After the provider confirms, Y after a new consent makes a pending B that inherits the confirmation; X is
/// refused while B is pending, and after the person approves B, when Y is refused too (the agent refreshes) and only a
/// token later than the approval and the leeway acts as B.
pub fn a_token_from_before_the_revoke_never_acts_as_a_later_grant(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let revoked = T0 + HOUR;
    let a = revoked_grant(store, &who, "client-a", revoked);
    let x = T0 + 30 * MINUTE;
    let confirmed = revoked + 10_000;
    store
        .record_revoke(&a, RevokeAnswer::Confirmed, confirmed)
        .unwrap();
    let y = confirmed + MINUTE + 1;
    let Admission::Pending {
        grant: b,
        created: true,
    } = admit(store, &who, "client-a", y, y, 2)
    else {
        panic!("Y makes B");
    };
    assert_eq!(b.not_before_ms, Some(confirmed));
    assert!(refused_as(
        &admit(store, &who, "client-a", x, y + 1, 3),
        &b.id
    ));
    let approved_at = y + 5 * MINUTE;
    let on = store
        .approve_grant(&who.person.id, &b.id, TierCap::read_only(), approved_at)
        .unwrap();
    assert_eq!(
        (on.state, on.not_before_ms),
        (GrantState::Active, Some(approved_at))
    );
    // X never acts as B, nor does Y: both are at or before the approval plus the leeway.
    for iat in [x, y, approved_at, approved_at + MINUTE] {
        let verdict = admit(store, &who, "client-a", iat, approved_at + 1, 4);
        assert!(refused_as(&verdict, &b.id), "iat {iat}: {verdict:?}");
    }
    let z = approved_at + MINUTE + 1;
    let Admission::Active(acts) = admit(store, &who, "client-a", z, z, 5) else {
        panic!("a token after the approval acts as B");
    };
    assert_eq!(acts.id, b.id);
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 2);
    assert_eq!(live_rows(store, &who.person.id, "client-a"), 1);
}

/// Scenario "Allow again: X minted before refused, Y minted after accepted": the person presses Allow again while the
/// provider never confirmed; the new active grant's bound is the time of the act, and no confirmation is needed. The
/// old grant's call is cancelled.
pub fn allow_again_refuses_a_token_minted_before_and_accepts_one_minted_after(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let revoked = T0 + HOUR;
    let a = revoked_grant(store, &who, "client-a", revoked);
    store
        .record_revoke(&a, RevokeAnswer::NotConfirmed, revoked)
        .unwrap();
    let x = revoked + MINUTE;
    assert!(refused_as(&admit(store, &who, "client-a", x, x, 2), &a));
    let pressed = revoked + 2 * HOUR;
    let cap = TierCap::of(&[RiskTier::Read, RiskTier::Change]);
    let b = store
        .allow_again(&who.person.id, &a, cap, &ticket(3), pressed)
        .unwrap();
    assert_eq!(b.id, ticket(3).id);
    assert_eq!(
        (b.state, b.cap, b.not_before_ms),
        (GrantState::Active, cap, Some(pressed))
    );
    assert_eq!(
        (b.person.clone(), b.workspace.clone()),
        (who.person.id.clone(), who.workspace.clone())
    );
    assert_eq!(live_rows(store, &who.person.id, "client-a"), 1);
    let cancelled = store.grant(&a).unwrap().unwrap();
    assert_eq!(
        (cancelled.idp_revoke, cancelled.next_attempt_ms),
        (IdpRevoke::Cancelled, None)
    );
    assert_eq!(store.due_revokes(pressed + 100 * HOUR, 10), Ok(vec![]));
    // X and anything up to the act plus the leeway are refused for the pair, whichever row is newest.
    for iat in [x, pressed - 1, pressed, pressed + MINUTE] {
        let verdict = admit(store, &who, "client-a", iat, pressed + 1, 4);
        assert!(refused_as(&verdict, &b.id), "iat {iat}: {verdict:?}");
    }
    // Y, minted after, is accepted as B with its cap, and the agent just refreshed.
    let y = pressed + MINUTE + 1;
    let Admission::Active(acts) = admit(store, &who, "client-a", y, y, 5) else {
        panic!("Y acts as B");
    };
    assert_eq!((acts.id, acts.cap), (b.id, cap));
}

/// Allow again while a pending grant of the pair exists approves that grant with the chosen cap, so the one live grant
/// of a pair never breaks: no new row, and the bound is the later of the inherited one and the act.
pub fn allow_again_while_a_grant_is_pending_approves_it(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let revoked = T0 + HOUR;
    let a = revoked_grant(store, &who, "client-a", revoked);
    let confirmed = revoked + MINUTE;
    store
        .record_revoke(&a, RevokeAnswer::Confirmed, confirmed)
        .unwrap();
    let y = confirmed + MINUTE + 1;
    let Admission::Pending { grant: b, .. } = admit(store, &who, "client-a", y, y, 2) else {
        panic!("Y makes B");
    };
    let pressed = y + HOUR;
    let cap = TierCap::of(&[RiskTier::Delete]);
    let on = store
        .allow_again(&who.person.id, &a, cap, &ticket(9), pressed)
        .unwrap();
    assert_eq!(
        (on.id.clone(), on.state, on.cap),
        (b.id.clone(), GrantState::Active, cap)
    );
    assert_eq!(on.not_before_ms, Some(pressed));
    assert_eq!(store.grants_of(&who.person.id).unwrap().len(), 2);
    assert_eq!(store.grant(&ticket(9).id), Ok(None));
    assert_eq!(live_rows(store, &who.person.id, "client-a"), 1);
}

/// Allow again works after a deny too: the denied pair has no confirmation, so the time of the act is the bound.
pub fn allow_again_lifts_a_deny(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let made = pending(store, &who, "client-a", T0, 1);
    store.deny_grant(&who.person.id, &made.id, T0 + 1).unwrap();
    let pressed = T0 + HOUR;
    let on = store
        .allow_again(
            &who.person.id,
            &made.id,
            TierCap::read_only(),
            &ticket(2),
            pressed,
        )
        .unwrap();
    assert_eq!(
        (on.state, on.not_before_ms),
        (GrantState::Active, Some(pressed))
    );
    assert_eq!(
        (
            store.grant(&made.id).unwrap().unwrap().idp_revoke,
            store.grants_of(&who.person.id).unwrap().len()
        ),
        (IdpRevoke::None, 2)
    );
    assert!(refused_as(
        &admit(store, &who, "client-a", pressed, pressed, 3),
        &on.id
    ));
    let y = pressed + MINUTE + 1;
    assert!(
        matches!(admit(store, &who, "client-a", y, y, 3), Admission::Active(g) if g.id == on.id)
    );
}

/// Allow again is for a revoked grant of a pair that has no active grant: an active or a pending grant is the wrong
/// state to name, and so is a pair that has an active grant already.
pub fn allow_again_refuses_a_grant_that_is_not_revoked_or_a_pair_that_is_active(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let p = &who.person.id;
    let cap = TierCap::read_only();
    let act = approved(store, &who, "client-a", T0, 1);
    let pend = pending(store, &who, "client-b", T0, 2);
    let wrong = |s| Err(IdentityError::WrongState(s));
    assert_eq!(
        store.allow_again(p, &act.id, cap, &ticket(5), T0 + 1),
        wrong(GrantState::Active)
    );
    assert_eq!(
        store.allow_again(p, &pend.id, cap, &ticket(5), T0 + 1),
        wrong(GrantState::Pending)
    );
    // A revoked grant of a pair whose newer grant is active.
    let revoked = store.revoke_grant(p, &act.id, T0 + 2).unwrap();
    let on = store
        .allow_again(p, &revoked.id, cap, &ticket(6), T0 + 3)
        .unwrap();
    assert_eq!(
        store.allow_again(p, &revoked.id, cap, &ticket(7), T0 + 4),
        wrong(GrantState::Active)
    );
    assert_eq!(store.grant(&ticket(7).id), Ok(None));
    assert_eq!(live_rows(store, p, "client-a"), 1);
    assert_eq!(on.state, GrantState::Active);
}

/// Allow again cancels every call to the provider that is still owed for the pair, queued or failed, so a late
/// retry cannot revoke the new grant's refresh tokens; an answer of a call already in flight is dropped.
pub fn allow_again_cancels_every_call_still_owed_for_the_pair(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let p = &who.person.id;
    let a = revoked_grant(store, &who, "client-a", T0 + HOUR);
    store
        .record_revoke(&a, RevokeAnswer::NotConfirmed, T0 + HOUR)
        .unwrap();
    let b = store
        .allow_again(p, &a, TierCap::read_only(), &ticket(2), T0 + 2 * HOUR)
        .unwrap();
    store.revoke_grant(p, &b.id, T0 + 3 * HOUR).unwrap();
    assert_eq!(store.due_revokes(T0 + 3 * HOUR, 10).unwrap().len(), 1);
    // A second Allow again cancels the queued call of the second grant, and A's stays cancelled.
    let c = store
        .allow_again(p, &b.id, TierCap::read_only(), &ticket(3), T0 + 4 * HOUR)
        .unwrap();
    for id in [&a, &b.id] {
        assert_eq!(
            store.grant(id).unwrap().unwrap().idp_revoke,
            IdpRevoke::Cancelled
        );
    }
    assert_eq!(store.due_revokes(T0 + 100 * HOUR, 10), Ok(vec![]));
    // The worker whose call was in flight drops its answer: nothing is confirmed, and the new grant is untouched.
    let late = store
        .record_revoke(&a, RevokeAnswer::Confirmed, T0 + 5 * HOUR)
        .unwrap();
    assert_eq!(
        (late.idp_revoke, late.confirmed_ms),
        (IdpRevoke::Cancelled, None)
    );
    assert_eq!(
        store.grant(&c.id).unwrap().unwrap().state,
        GrantState::Active
    );
    // A cancelled call is not retried.
    assert_eq!(
        store.retry_revoke(p, &a, T0 + 6 * HOUR),
        Err(IdentityError::NotRetryable(IdpRevoke::Cancelled))
    );
    assert_eq!(live_rows(store, p, "client-a"), 1);
}

/// Allow again that cannot be done writes nothing: over the cap of the person, with an id that is taken, by another
/// person, or for a disabled person, the call owed to the provider stays queued.
pub fn an_allow_again_that_is_refused_cancels_nothing(store: &mut impl IdentityStore) {
    let (who, other) = (person(store, 1), person(store, 2));
    let p = &who.person.id;
    let cap = TierCap::read_only();
    let a = revoked_grant(store, &who, "client-a", T0 + HOUR);
    for n in 0..MAX_GRANTS_PER_PERSON {
        let n = u8::try_from(n).unwrap();
        pending(store, &who, &format!("other-{n}"), T0, 10 + n);
    }
    let queued = |store: &dyn IdentityStore| store.grant(&a).unwrap().unwrap().idp_revoke;
    assert_eq!(
        store.allow_again(p, &a, cap, &ticket(60), T0 + 2 * HOUR),
        Err(IdentityError::GrantLimit)
    );
    assert_eq!(queued(store), IdpRevoke::Queued);
    assert_eq!(store.grant(&ticket(60).id), Ok(None));
    // Free a slot: a taken id is refused.
    let first = store.grants_of(p).unwrap()[1].id.clone();
    store.deny_grant(p, &first, T0 + 1).unwrap();
    assert_eq!(
        store.allow_again(p, &a, cap, &ticket(10), T0 + 2 * HOUR),
        Err(IdentityError::IdTaken)
    );
    assert_eq!(queued(store), IdpRevoke::Queued);
    assert_eq!(
        store.allow_again(&other.person.id, &a, cap, &ticket(61), T0 + 2 * HOUR),
        Err(IdentityError::UnknownGrant)
    );
    store.disable(p, T0 + 3 * HOUR).unwrap();
    assert_eq!(
        store.allow_again(p, &a, cap, &ticket(62), T0 + 4 * HOUR),
        Err(IdentityError::Disabled)
    );
}

/// Allow again keeps the label of the grant it names unless the client gave a name this time.
pub fn allow_again_keeps_the_label_unless_a_name_is_given(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let p = &who.person.id;
    let first = crate::GrantTicket {
        id: ticket(1).id,
        name: Some("Review bot".to_owned()),
    };
    let Ok(Admission::Pending { grant, .. }) =
        store.admit_token(&claim(&who, "client-a", T0), &first, T0)
    else {
        panic!("a new grant");
    };
    store.deny_grant(p, &grant.id, T0 + 1).unwrap();
    let kept = store
        .allow_again(p, &grant.id, TierCap::read_only(), &ticket(2), T0 + 2)
        .unwrap();
    assert_eq!(kept.label, "Review bot");
    store.revoke_grant(p, &kept.id, T0 + 3).unwrap();
    let renamed = crate::GrantTicket {
        id: ticket(3).id,
        name: Some("Review bot 2".to_owned()),
    };
    let again = store
        .allow_again(p, &kept.id, TierCap::read_only(), &renamed, T0 + 4)
        .unwrap();
    assert_eq!(again.label, "Review bot 2");
}

/// A second revoke cycle inherits the largest bound of the pair: a token between the two confirmations is refused, and
/// a token past the second makes a pending grant that carries it.
pub fn a_second_revoke_cycle_inherits_the_largest_bound(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let p = &who.person.id;
    let a = revoked_grant(store, &who, "client-a", T0 + HOUR);
    let first_confirm = T0 + 2 * HOUR;
    store
        .record_revoke(&a, RevokeAnswer::Confirmed, first_confirm)
        .unwrap();
    let y = first_confirm + 2 * MINUTE;
    let Admission::Pending { grant: b, .. } = admit(store, &who, "client-a", y, y, 2) else {
        panic!("B");
    };
    store
        .approve_grant(p, &b.id, TierCap::read_only(), y + 1)
        .unwrap();
    store.revoke_grant(p, &b.id, y + HOUR).unwrap();
    let second_confirm = y + 2 * HOUR;
    store
        .record_revoke(&b.id, RevokeAnswer::Confirmed, second_confirm)
        .unwrap();
    let between = second_confirm - HOUR;
    assert!(refused_as(
        &admit(store, &who, "client-a", between, second_confirm + 1, 3),
        &b.id
    ));
    let z = second_confirm + MINUTE + 1;
    let Admission::Pending {
        grant: c,
        created: true,
    } = admit(store, &who, "client-a", z, z, 4)
    else {
        panic!("C");
    };
    assert_eq!(c.not_before_ms, Some(second_confirm));
    assert_eq!(live_rows(store, p, "client-a"), 1);
    assert_eq!(store.grants_of(p).unwrap().len(), 3);
}

/// A bound is never before the revoke it follows, even when the clock of the store went back between the revoke and the
/// act of the person: a token minted at or before the revoke does not act as the new grant.
pub fn a_bound_is_never_before_the_revoke_when_the_clock_went_back(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let revoked = T0 + HOUR;
    let a = revoked_grant(store, &who, "client-a", revoked);
    let behind = T0;
    let b = store
        .allow_again(&who.person.id, &a, TierCap::read_only(), &ticket(2), behind)
        .unwrap();
    assert_eq!(b.not_before_ms, Some(revoked));
    let before = revoked + MINUTE;
    assert!(refused_as(
        &admit(store, &who, "client-a", before, before, 3),
        &b.id
    ));
    let after = revoked + MINUTE + 1;
    assert!(
        matches!(admit(store, &who, "client-a", after, after, 3), Admission::Active(g) if g.id == b.id)
    );
}
