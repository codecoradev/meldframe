//! A written history for the same world and the same invariants as the seeded ones: every state the coverage list asks
//! for is reached by a fixed sequence of calls, so the list holds at any number of seeds (20 under WASM, one when a
//! seed is replayed). The states that need a long chain of unlucky calls at random (a call to the provider that fails
//! sixteen times running, a bound that holds a token back) are the reason it exists.

use meldframe_identity::{
    GrantState, IdentityStore, IdpRevoke, LEEWAY_MS, MAX_SESSIONS_PER_PERSON, RevokeAnswer, TierCap,
};

use crate::sim::{HOUR, LIMITS, Sim, T0};

const A: &str = "client-a";

impl Sim {
    fn at(&mut self, ms: u64) {
        self.now = ms;
        self.high = self.high.max(ms);
    }

    /// Every call below is followed by the checks the random histories make after each of theirs.
    fn token_then_check(&mut self, p: usize, iat: u64) {
        self.token_with(p, A, iat);
        self.check();
    }

    pub(crate) fn scripted(&mut self) {
        let (p0, p1) = (0, 1);
        let id0 = self.people[p0].person.id.clone();
        let id1 = self.people[p1].person.id.clone();
        let cap = TierCap::read_only;

        // A session that will outlive its absolute limit while nobody ends it.
        self.start_for(p1);
        self.check();

        // First grant of a pair: pending, then approved and admitted, then revoked and denied.
        self.at(T0);
        self.token_then_check(p0, T0);
        let first = self.grants(p0).pop().expect("the token made a grant");
        self.store
            .approve_grant(&id0, &first.id, cap(), T0)
            .unwrap();
        self.token_then_check(p0, T0 + 1);
        self.at(T0 + 1_000);
        self.store.revoke_grant(&id0, &first.id, self.now).unwrap();
        self.check();
        self.token_then_check(p0, T0 + 2_000);

        // The provider confirms: a token at or before the bound stays refused, a later one is a new consent.
        self.at(T0 + 3_000);
        let done = self.record_with(&first.id, RevokeAnswer::Confirmed);
        assert_eq!(done.idp_revoke, IdpRevoke::Confirmed);
        self.check();
        self.token_then_check(p0, T0 + 3_000);
        self.at(T0 + 100_000);
        self.token_then_check(p0, T0 + 3_000 + LEEWAY_MS + 1);
        let second = self.grants(p0).pop().expect("the new consent is a grant");
        assert_eq!(second.state, GrantState::Pending);

        // Approved now, the new grant holds back a token issued before the approval and admits a later one.
        self.store
            .approve_grant(&id0, &second.id, cap(), self.now)
            .unwrap();
        self.check();
        self.token_then_check(p0, self.now);
        self.at(T0 + 200_000);
        self.token_then_check(p0, T0 + 100_000 + LEEWAY_MS + 1);

        // A revoke the provider never confirms is retried on its schedule until it gives up, a day later.
        self.store.revoke_grant(&id0, &second.id, self.now).unwrap();
        self.check();
        let mut last = self.grants(p0).pop().unwrap();
        while last.idp_revoke == IdpRevoke::Queued {
            let due = last.next_attempt_ms.expect("a queued call has a time");
            self.at(due);
            last = self.record_with(&second.id, RevokeAnswer::NotConfirmed);
            self.check();
        }
        assert_eq!(last.idp_revoke, IdpRevoke::Failed);

        // The person allows the client again after the call gave up, and the clock goes back.
        self.at(self.now + HOUR);
        assert!(self.allow_again_of(p0, &last), "allow again was refused");
        self.check();
        self.move_clock(true, 10 * 60_000);
        self.check();

        // Sessions: the eleventh sign-in ends the oldest, a logout ends the rest, and the first one has outlived its limit.
        for _ in 0..=MAX_SESSIONS_PER_PERSON {
            self.start_for(p0);
        }
        self.check();
        self.logout_with(Some("user1"), None);
        self.check();
        let lived = self.store.sessions_of(&id1, self.now, &LIMITS).unwrap();
        assert!(lived.is_empty(), "the first session outlived its limit");

        // A person who is disabled is refused a token and a session.
        self.disable_third();
        self.token_then_check(2, self.now);
        self.start_for(2);
        self.check();
    }
}
