//! What the fake is told (`Settings`: the clock and the life of a token) and what it keeps (the switches, the delay and
//! the skew, the keys), behind one lock that is never held across an await.

use crate::keys::Key;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The time the fake writes into tokens: the system's, or a fixed second a test moves (`set`).
#[derive(Debug, Clone, Default)]
pub struct Clock(Arc<AtomicU64>);

impl Clock {
    pub fn system() -> Clock {
        Clock::default()
    }
    pub fn fixed(secs: u64) -> Clock {
        Clock(Arc::new(AtomicU64::new(secs.max(1))))
    }
    pub fn set(&self, secs: u64) {
        self.0.store(secs.max(1), Ordering::SeqCst);
    }
    pub fn now(&self) -> u64 {
        match self.0.load(Ordering::SeqCst) {
            0 => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            fixed => fixed,
        }
    }
}

/// What a `FakeIdp` starts with.
#[derive(Debug, Clone)]
pub struct Settings {
    pub clock: Clock,
    /// The life of an access token and of an ID token, in seconds.
    pub token_ttl: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            clock: Clock::system(),
            token_ttl: 3600,
        }
    }
}

/// A failure the fake can be told to commit. Each is a state a consumer must refuse or survive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Every connection is dropped as it is accepted: the provider is not there. A connection that is open already is
    /// reset at its next read or write.
    Down,
    /// Every endpoint answers `500` with an empty body.
    Empty500,
    /// Every token names another issuer.
    WrongIssuer,
    /// Every token is for another audience.
    WrongAudience,
    /// Every token expired an hour ago.
    Expired,
    /// Every token's signature has a byte changed.
    BadSignature,
    /// Every token's header names the `typ` of another kind of token.
    WrongType,
}

#[derive(Debug)]
pub(crate) struct Inner {
    pub faults: Vec<Fault>,
    pub delay: Duration,
    pub skew: i64,
    pub published: Vec<Key>,
    pub signer: Key,
    pub counter: u64,
}

impl Inner {
    pub fn has(&self, fault: Fault) -> bool {
        self.faults.contains(&fault)
    }
    /// A fresh unguessable text with a readable prefix.
    pub fn random(&mut self, prefix: &str) -> String {
        use base64::Engine as _;
        let mut bytes = [0u8; 18];
        getrandom::fill(&mut bytes).expect("the system has randomness");
        self.counter += 1;
        let text = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
        format!("{prefix}{}-{text}", self.counter)
    }
}

#[derive(Debug)]
pub(crate) struct Shared {
    pub issuer: String,
    pub settings: Settings,
    inner: Mutex<Inner>,
}

impl Shared {
    pub fn new(issuer: String, settings: Settings) -> Shared {
        Shared {
            issuer,
            settings,
            inner: Mutex::new(Inner {
                faults: Vec::new(),
                delay: Duration::ZERO,
                skew: 0,
                published: vec![Key::A],
                signer: Key::A,
                counter: 0,
            }),
        }
    }
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn now(&self) -> u64 {
        self.settings.clock.now()
    }
}
