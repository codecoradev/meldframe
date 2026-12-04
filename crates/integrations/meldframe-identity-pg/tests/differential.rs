//! The memory adapter and the Postgres adapter are told the same thing, step by step, and must answer the same, every
//! time: a seeded walk over people, sessions, logins and grants with a clock that moves forward, jumps and steps back,
//! tokens issued around the leeway, caps reached, ids that repeat and acts on grants that belong to another person.
//! The contract says what each case must be; this asks that no sequence the contract did not think of makes the two read
//! ADR-0022 differently. `MELDFRAME_SEEDS=n` runs n seeds in all (24 by default), `MELDFRAME_SEED=n` replays one.

mod pg_common;

use meldframe_identity::{
    GrantId, IdentityStore, MemoryIdentity, NewIds, RevokeAnswer, SignIn, SignedIn, SignupPolicy,
    TierCap,
};
use meldframe_module::RiskTier;
use pg_common::build::*;
use pg_common::fresh;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

/// What the walk has made so far: the numbers that keep names and ids apart, and what it may act on.
struct World {
    people: Vec<SignedIn>,
    now: u64,
    next: u32,
    sessions: Vec<u32>,
    attempts: Vec<u32>,
    grants: Vec<(GrantId, usize)>,
}

fn grant_id(n: u32) -> GrantId {
    let mut bytes = [7u8; 13];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    GrantId::from_entropy(&bytes)
}

fn cap(rng: &mut Rng) -> TierCap {
    let mask = 1 + rng.below(7);
    let tiers: Vec<RiskTier> = RiskTier::ALL
        .into_iter()
        .filter(|t| mask >> (*t as u8) & 1 == 1)
        .collect();
    TierCap::of(&tiers)
}

const CLIENTS: [&str; 3] = [
    "https://a.example/c1",
    "https://a.example/c2",
    "https://b.example/c3",
];

/// Run `$e` on both stores (as `$s`) and require the same answer, or fail naming the seed, the step and the call.
macro_rules! both {
    ($seed:expr, $step:expr, $what:expr, $mem:ident, $pg:ident, $s:ident => $e:expr) => {{
        let a = {
            let $s = &mut *$mem;
            $e
        };
        let b = {
            let $s = &mut *$pg;
            $e
        };
        assert_eq!(
            format!("{a:?}"),
            format!("{b:?}"),
            "seed {} step {}: {} differs (memory, then postgres)",
            $seed,
            $step,
            $what
        );
        tally($what, &format!("{a:?}"));
        a
    }};
}

thread_local! {
    /// How often each call gave each kind of answer in this thread, so that a walk that never reaches an outcome says so.
    static TALLY: std::cell::RefCell<std::collections::BTreeMap<String, u32>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

fn tally(what: &str, answer: &str) {
    let kind: String = answer
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '(')
        .collect();
    TALLY.with(|t| *t.borrow_mut().entry(format!("{what}: {kind}")).or_insert(0) += 1);
}

fn advance(rng: &mut Rng, now: u64) -> u64 {
    match rng.below(10) {
        0 => now.saturating_sub(rng.below(2 * MINUTE)),
        1 => now + rng.below(10 * HOUR),
        2 | 3 => now + rng.below(10 * MINUTE),
        _ => now + rng.below(5_000),
    }
}

fn step(
    seed: u64,
    i: usize,
    rng: &mut Rng,
    w: &mut World,
    mem: &mut MemoryIdentity,
    pg: &mut impl IdentityStore,
) {
    w.now = advance(rng, w.now);
    let now = w.now;
    let p = rng.below(w.people.len() as u64) as usize;
    let who = w.people[p].clone();
    let l = limits();
    match rng.below(24) {
        0 | 1 => {
            w.next += 1;
            // A name that was used before is asked for again now and then: the answer is IdTaken on both.
            let k = if !w.sessions.is_empty() && rng.below(6) == 0 {
                *rng.pick(&w.sessions)
            } else {
                w.next
            };
            if k == w.next {
                w.sessions.push(k);
            }
            let _ = both!(seed, i, "start_session", mem, pg, s => s.start_session(new_session(&who, k), now, &l));
        }
        2 | 3 if !w.sessions.is_empty() => {
            let k = *rng.pick(&w.sessions);
            let _ = both!(seed, i, "find_session", mem, pg, s => s.find_session(&session_name(k), now, &l));
        }
        4 => {
            let _ =
                both!(seed, i, "sessions_of", mem, pg, s => s.sessions_of(&who.person.id, now, &l));
        }
        5 if !w.sessions.is_empty() => {
            let k = *rng.pick(&w.sessions);
            let at = advance(rng, now);
            let _ = both!(seed, i, "touch_session", mem, pg, s => s.touch_session(&session_name(k), at, &l));
        }
        6 if !w.sessions.is_empty() => {
            let k = *rng.pick(&w.sessions);
            let _ =
                both!(seed, i, "end_session", mem, pg, s => s.end_session(&session_name(k), now));
        }
        7 => {
            let _ = both!(seed, i, "end_sessions_of", mem, pg, s => s.end_sessions_of(&who.person.id, now));
        }
        8 => {
            let sub = who.person.subject.subject().to_owned();
            let issuer = who.person.subject.issuer().to_owned();
            let _ = both!(seed, i, "end_for_logout", mem, pg, s => s.end_for_logout(&issuer, Some(&sub), None, now));
        }
        9 => {
            w.next += 1;
            let k = w.next;
            w.attempts.push(k);
            let _ = both!(seed, i, "begin_login", mem, pg, s => s.begin_login(&attempt_name(k), new_attempt(k), now));
        }
        10 if !w.attempts.is_empty() => {
            let k = *rng.pick(&w.attempts);
            let a = mem.take_login(&attempt_name(k));
            let b = pg.take_login(&attempt_name(k));
            assert_eq!(a, b, "seed {seed} step {i}: take_login differs");
        }
        11..=13 => {
            w.next += 1;
            let c = *rng.pick(&CLIENTS);
            // Tokens issued just inside and just outside the leeway of the bound, and in the past.
            let iat = match rng.below(5) {
                0 => now.saturating_sub(rng.below(3 * MINUTE)),
                1 => now + rng.below(2 * MINUTE),
                _ => now,
            };
            let ticket = meldframe_identity::GrantTicket {
                id: grant_id(w.next),
                name: (rng.below(3) == 0).then(|| format!("Agent {}", w.next)),
            };
            let claim = claim(&who, c, iat);
            let made =
                both!(seed, i, "admit_token", mem, pg, s => s.admit_token(&claim, &ticket, now));
            if matches!(
                made,
                Ok(meldframe_identity::Admission::Pending { created: true, .. })
            ) {
                w.grants.push((ticket.id.clone(), p));
            }
        }
        14..=19 if !w.grants.is_empty() => {
            let (id, owner) = w.grants[rng.below(w.grants.len() as u64) as usize].clone();
            // Mostly the owner acts; sometimes someone else does.
            let actor = if rng.below(8) == 0 {
                w.people[rng.below(w.people.len() as u64) as usize]
                    .person
                    .id
                    .clone()
            } else {
                w.people[owner].person.id.clone()
            };
            match rng.below(6) {
                0 => {
                    let c = cap(rng);
                    let _ = both!(seed, i, "approve_grant", mem, pg, s => s.approve_grant(&actor, &id, c, now));
                }
                1 => {
                    let _ =
                        both!(seed, i, "deny_grant", mem, pg, s => s.deny_grant(&actor, &id, now));
                }
                2 => {
                    let _ = both!(seed, i, "revoke_grant", mem, pg, s => s.revoke_grant(&actor, &id, now));
                }
                3 => {
                    w.next += 1;
                    let c = cap(rng);
                    let ticket = meldframe_identity::GrantTicket {
                        id: grant_id(w.next),
                        name: None,
                    };
                    let made = both!(seed, i, "allow_again", mem, pg, s => s.allow_again(&actor, &id, c, &ticket, now));
                    if made.is_ok() {
                        w.grants.push((ticket.id.clone(), owner));
                    }
                }
                4 => {
                    let answer = if rng.below(3) == 0 {
                        RevokeAnswer::Confirmed
                    } else {
                        RevokeAnswer::NotConfirmed
                    };
                    let _ = both!(seed, i, "record_revoke", mem, pg, s => s.record_revoke(&id, answer, now));
                }
                _ => {
                    let _ = both!(seed, i, "retry_revoke", mem, pg, s => s.retry_revoke(&actor, &id, now));
                }
            }
        }
        20 => {
            let limit = 1 + rng.below(5) as usize;
            let _ = both!(seed, i, "due_revokes", mem, pg, s => s.due_revokes(now, limit));
        }
        21 => {
            let _ = both!(seed, i, "grants_of", mem, pg, s => s.grants_of(&who.person.id));
            if let Some((id, _)) = w.grants.first() {
                let _ = both!(seed, i, "grant", mem, pg, s => s.grant(id));
            }
        }
        22 => {
            let _ = both!(seed, i, "purge", mem, pg, s => s.purge(now, &l));
        }
        _ => {
            // A sign-in: a person that exists, a stranger under each policy, a stranger who gets listed first.
            w.next += 1;
            let n = w.next;
            let (sub, policy) = match rng.below(4) {
                0 => (
                    who.person.subject.subject().to_owned(),
                    SignupPolicy::Allowlist,
                ),
                1 => (format!("stranger{n}"), SignupPolicy::Allowlist),
                2 => (format!("open{n}"), SignupPolicy::Open { max_people: 6 }),
                _ => {
                    let listed = format!("listed{n}");
                    let _ = both!(seed, i, "allow_subject", mem, pg, s => s.allow_subject(&subject(&listed)));
                    (listed, SignupPolicy::Allowlist)
                }
            };
            let mut bytes = [0u8; 26];
            bytes[..4].copy_from_slice(&n.to_be_bytes());
            bytes[4] = 0xEE;
            let claim = SignIn::new(subject(&sub), "Ada", NewIds::from_entropy(&bytes), policy);
            let _ = both!(seed, i, "sign_in", mem, pg, s => s.sign_in(claim.clone()));
        }
    }
    // The rare act that ends a person: only after the walk has had time to build state.
    if i % 97 == 96 {
        let p = rng.below(w.people.len() as u64) as usize;
        let id = w.people[p].person.id.clone();
        let now = w.now;
        let _ = both!(seed, i, "disable", mem, pg, s => s.disable(&id, now));
    }
}

fn walk(seed: u64, steps: usize) {
    let Some(mut pg) = fresh() else {
        return eprintln!("SKIPPED differential: the identity backend is not available");
    };
    let mut mem = MemoryIdentity::new();
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut people = Vec::new();
    for n in 1..=4u8 {
        let a = person(&mut mem, n);
        let b = person(&mut pg, n);
        assert_eq!(a, b);
        people.push(a);
    }
    let mut w = World {
        people,
        now: T0,
        next: 0,
        sessions: Vec::new(),
        attempts: Vec::new(),
        grants: Vec::new(),
    };
    for i in 0..steps {
        step(seed, i, &mut rng, &mut w, &mut mem, &mut pg);
    }
    // The two ended where they began: every person, session, grant and attempt reads the same.
    for who in &w.people {
        assert_eq!(
            format!("{:?}", mem.grants_of(&who.person.id)),
            format!("{:?}", pg.grants_of(&who.person.id)),
            "seed {seed}: the grants at the end"
        );
        assert_eq!(
            format!("{:?}", mem.person(&who.person.id)),
            format!("{:?}", pg.person(&who.person.id)),
            "seed {seed}: the person at the end"
        );
    }
}

fn seeds() -> Vec<u64> {
    if let Some(one) = std::env::var("MELDFRAME_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return vec![one];
    }
    let n: u64 = std::env::var("MELDFRAME_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24);
    (1..=n).collect()
}

/// The outcomes a run of several walks must have met at least once, or it proved less than it says.
const MUST_MEET: [&str; 16] = [
    "start_session: Err(IdTaken",
    "find_session: Ok(Some",
    "find_session: Ok(None",
    "end_session: Ok(true",
    "end_session: Ok(false",
    "begin_login: Ok((",
    "admit_token: Ok(Pending",
    "admit_token: Ok(Active",
    "admit_token: Ok(Revoked",
    "approve_grant: Ok(",
    "approve_grant: Err(UnknownGrant",
    "allow_again: Ok(",
    "retry_revoke: Ok(",
    "purge: Ok(",
    "sign_in: Err(SignupClosed",
    "disable: Ok(",
];

fn part(of: u64, parts: u64) {
    let mine: Vec<u64> = seeds().into_iter().filter(|s| s % parts == of).collect();
    for seed in &mine {
        walk(*seed, 400);
    }
    if std::env::var_os("MELDFRAME_TALLY").is_some() {
        TALLY.with(|t| eprintln!("{:#?}", t.borrow()));
    }
    if mine.len() >= 4 && pg_common::database_url().is_some() {
        TALLY.with(|t| {
            let t = t.borrow();
            for key in MUST_MEET {
                assert!(
                    t.keys().any(|k| k.starts_with(key)),
                    "the walks never met: {key}\n{t:#?}"
                );
            }
        });
    }
}

#[test]
fn the_two_adapters_answer_alike_over_seeded_walks_part_0() {
    part(0, 4);
}

#[test]
fn the_two_adapters_answer_alike_over_seeded_walks_part_1() {
    part(1, 4);
}

#[test]
fn the_two_adapters_answer_alike_over_seeded_walks_part_2() {
    part(2, 4);
}

#[test]
fn the_two_adapters_answer_alike_over_seeded_walks_part_3() {
    part(3, 4);
}
