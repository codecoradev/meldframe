//! The simulated world of the seeded histories: three people, a clock, and the calls on sessions.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    Grant, GrantId, GrantTicket, IdentityStore, MAX_SESSIONS_PER_PERSON, MemoryIdentity, NewIds,
    NewSession, PersonId, SessionName, SessionSecret, SignIn, SignedIn, SignupPolicy, Subject,
};

pub(crate) const T0: u64 = 1_700_000_000_000;
pub(crate) const HOUR: u64 = 3_600_000;
pub(crate) const LIMITS: SessionLimits = SessionLimits {
    idle_ms: 8 * HOUR,
    absolute_ms: 24 * HOUR,
};
pub(crate) const CLIENTS: [&str; 4] = ["client-a", "client-b", "client-c", "client-d"];

/// SplitMix64: small, fixed and the same on every platform.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

pub(crate) fn seeds() -> Vec<u64> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(one) = std::env::var("MELDFRAME_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
        {
            return vec![one];
        }
        let count = std::env::var("MELDFRAME_SEEDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(300);
        (0..count).collect()
    }
    #[cfg(target_arch = "wasm32")]
    {
        (0..20).collect()
    }
}

pub(crate) struct Sim {
    pub(crate) seed: u64,
    pub(crate) rng: Rng,
    pub(crate) store: MemoryIdentity,
    pub(crate) now: u64,
    /// The latest time the store was given: the cap of ten is judged there, as a clock that stepped back and forward is not a reason for an eleventh session.
    pub(crate) high: u64,
    pub(crate) people: Vec<SignedIn>,
    pub(crate) next_id: u64,
    /// Sessions that began: the cookie name and the person, and the largest `last_seen_ms` read for each.
    pub(crate) sessions: Vec<(SessionName, usize)>,
    pub(crate) seen: BTreeMap<SessionName, u64>,
    pub(crate) dead: BTreeSet<SessionName>,
    pub(crate) known_grants: BTreeMap<PersonId, usize>,
    pub(crate) disabled: BTreeSet<usize>,
    /// How often each interesting thing happened: a history that never reaches them proves nothing.
    pub(crate) hits: RefCell<BTreeMap<&'static str, usize>>,
}

impl Sim {
    pub(crate) fn hit(&self, what: &'static str) {
        *self.hits.borrow_mut().entry(what).or_default() += 1;
    }

    pub(crate) fn new(seed: u64) -> Self {
        let mut store = MemoryIdentity::new();
        let mut people = Vec::new();
        for n in 1..=3u8 {
            let claim = SignIn::new(
                Subject::new("https://id.example/", &format!("user{n}")).unwrap(),
                "Ada",
                NewIds::from_entropy(&[n; 26]),
                SignupPolicy::Open { max_people: 10 },
            );
            people.push(store.sign_in(claim).unwrap());
        }
        Sim {
            seed,
            rng: Rng(seed ^ 0xD1B5_4A32_D192_ED03),
            store,
            now: T0,
            high: T0,
            people,
            next_id: 1,
            sessions: Vec::new(),
            seen: BTreeMap::new(),
            dead: BTreeSet::new(),
            known_grants: BTreeMap::new(),
            disabled: BTreeSet::new(),
            hits: RefCell::default(),
        }
    }

    pub(crate) fn fail(&self, what: &str) -> ! {
        panic!(
            "seed {}: {what} (replay with MELDFRAME_SEED={})",
            self.seed, self.seed
        )
    }

    pub(crate) fn fresh(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub(crate) fn ticket(&mut self) -> GrantTicket {
        let n = self.fresh();
        let mut bytes = [0u8; 13];
        bytes[..8].copy_from_slice(&n.to_be_bytes());
        GrantTicket {
            id: GrantId::from_entropy(&bytes),
            name: None,
        }
    }

    pub(crate) fn person(&mut self) -> usize {
        usize::try_from(self.rng.below(3)).unwrap()
    }

    pub(crate) fn grants(&self, p: usize) -> Vec<Grant> {
        self.store.grants_of(&self.people[p].person.id).unwrap()
    }

    pub(crate) fn pick_grant(&mut self, p: usize) -> Option<Grant> {
        let all = self.grants(p);
        (!all.is_empty())
            .then(|| all[usize::try_from(self.rng.below(all.len() as u64)).unwrap()].clone())
    }

    pub(crate) fn step(&mut self) {
        match self.rng.below(100) {
            0..=9 => self.advance(),
            10..=17 => self.start_session(),
            18..=21 => self.touch_session(),
            22..=24 => self.end_session(),
            25..=26 => self.end_everywhere(),
            27..=28 => self.logout(),
            29..=49 => self.token(),
            50..=57 => self.approve(),
            58..=60 => self.deny(),
            61..=66 => self.revoke(),
            67..=73 => self.record(),
            74..=78 => self.allow_again(),
            79..=81 => self.retry(),
            82..=83 => self.disable(),
            84..=85 => self.burst(),
            _ => self.touch_session(),
        }
    }

    pub(crate) fn advance(&mut self) {
        let back = self.rng.below(10) == 0;
        let span = match self.rng.below(40) {
            0 => 26 * HOUR,
            1..=10 => 6 * HOUR,
            _ => 5 * 60_000,
        };
        let by = self.rng.below(span);
        self.move_clock(back, by);
    }

    /// Move the clock by `by`, forward or back (never earlier than an hour before the start).
    pub(crate) fn move_clock(&mut self, back: bool, by: u64) {
        if back {
            self.hit("clock_back");
        }
        self.now = if back {
            self.now.saturating_sub(by).max(T0 - HOUR)
        } else {
            self.now + by
        };
        self.high = self.high.max(self.now);
    }

    /// Eleven sign-ins of one person at once: the only way to reach the cap of ten with this few people.
    pub(crate) fn burst(&mut self) {
        let p = self.person();
        for _ in 0..=MAX_SESSIONS_PER_PERSON {
            self.start_for(p);
        }
    }

    pub(crate) fn start_session(&mut self) {
        let p = self.person();
        self.start_for(p);
    }

    pub(crate) fn start_for(&mut self, p: usize) {
        let n = self.fresh();
        let mut bytes = [0xC3u8; 32];
        bytes[..8].copy_from_slice(&n.to_be_bytes());
        let secret = SessionSecret::from_entropy(&bytes).unwrap();
        let who = &self.people[p];
        let new = NewSession::new(
            secret.name(),
            who.person.id.clone(),
            who.workspace.clone(),
            Some(&format!("sid-{}", n % 5)),
        )
        .unwrap();
        match self.store.start_session(new, self.now, &LIMITS) {
            Ok(started) => {
                if !started.evicted.is_empty() {
                    self.hit("evicted");
                }
                self.dead.extend(started.evicted.iter().cloned());
                self.sessions.push((secret.name(), p));
                let live = self
                    .store
                    .sessions_of(&who.person.id, self.now, &LIMITS)
                    .unwrap();
                if live.len() > MAX_SESSIONS_PER_PERSON {
                    self.fail("more than ten live sessions");
                }
            }
            Err(e) if self.disabled.contains(&p) => {
                assert_eq!(e.to_string(), "the person is disabled")
            }
            Err(e) => self.fail(&format!("a session was refused: {e}")),
        }
    }

    pub(crate) fn some_session(&mut self) -> Option<(SessionName, usize)> {
        let at = usize::try_from(self.rng.below(self.sessions.len().max(1) as u64)).unwrap();
        self.sessions.get(at).cloned()
    }

    pub(crate) fn touch_session(&mut self) {
        if let Some((name, _)) = self.some_session() {
            let at = self.now.saturating_sub(self.rng.below(1_000));
            self.store.touch_session(&name, at, &LIMITS).unwrap();
        }
    }

    pub(crate) fn end_session(&mut self) {
        if let Some((name, _)) = self.some_session() {
            self.store.end_session(&name, self.now).unwrap();
            self.dead.insert(name);
        }
    }

    pub(crate) fn end_everywhere(&mut self) {
        let p = self.person();
        let ended = self
            .store
            .end_sessions_of(&self.people[p].person.id, self.now)
            .unwrap();
        self.dead.extend(ended);
    }

    pub(crate) fn logout(&mut self) {
        let sid = format!("sid-{}", self.rng.below(5));
        let sub = format!("user{}", self.rng.below(4) + 1);
        let (sub, sid) = match self.rng.below(3) {
            0 => (Some(sub.as_str()), None),
            1 => (None, Some(sid.as_str())),
            _ => (Some(sub.as_str()), Some(sid.as_str())),
        };
        self.logout_with(sub, sid);
    }

    /// A back-channel logout of the provider for a subject, a session of the provider, or both.
    pub(crate) fn logout_with(&mut self, sub: Option<&str>, sid: Option<&str>) {
        let ended = self
            .store
            .end_for_logout("https://id.example/", sub, sid, self.now)
            .unwrap();
        if !ended.is_empty() {
            self.hit("logout_ended");
        }
        self.dead.extend(ended);
    }

    pub(crate) fn disable(&mut self) {
        // Only the third person is ever disabled, and rarely, so that the other two live through whole histories.
        if self.rng.below(8) != 0 {
            return;
        }
        self.disable_third();
    }

    pub(crate) fn disable_third(&mut self) {
        let done = self
            .store
            .disable(&self.people[2].person.id, self.now)
            .unwrap();
        self.dead.extend(done.sessions);
        self.hit("disabled");
        self.disabled.insert(2);
    }

    /// What must hold after every call.
    pub(crate) fn check(&mut self) {
        for p in 0..3 {
            self.check_grants(p);
            let id = self.people[p].person.id.clone();
            let live = self.store.sessions_of(&id, self.high, &LIMITS).unwrap();
            if live.len() > MAX_SESSIONS_PER_PERSON {
                self.fail("more than ten live sessions of a person");
            }
        }
        self.check_sessions();
        self.check_queue();
    }

    pub(crate) fn check_sessions(&mut self) {
        for (name, _) in self.sessions.clone() {
            let found = self.store.find_session(&name, self.now, &LIMITS).unwrap();
            match found {
                Some(s) => {
                    if self.dead.contains(&name) {
                        self.fail("a session that ended was found");
                    }
                    if !LIMITS.live(self.now, s.created_ms, s.last_seen_ms) {
                        self.fail("a session found is over its limits");
                    }
                    let seen = self.seen.entry(name).or_insert(0);
                    if s.last_seen_ms < *seen || s.last_seen_ms < s.created_ms {
                        self.fail("the last use of a session went back");
                    }
                    *seen = s.last_seen_ms;
                }
                None if !self.dead.contains(&name) => self.hit("expired_or_unknown"),
                None => {}
            }
        }
    }
}
