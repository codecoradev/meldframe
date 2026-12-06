//! The grants an agent's open sockets are bound to (ADR-0022, slice 16a): how a revoked grant ends the sockets that were
//! opened with its tokens.
//!
//! A socket asks whether the credential that opened it still lives through a [`SessionRef`], and ends when the answer is
//! no. A sign-in session has a row and an index ([`crate::SessionAuthenticator`]); a grant has the table the bearer
//! resolver reads on every call, and **no JWT can be revoked before it expires**, so a socket opened with one would keep
//! its stream for the life of the token after the person revoked the grant. [`LiveGrants`] is the index that closes that
//! gap: the resolver [`LiveGrants::admit`]s a grant it found active (the identity it makes carries
//! [`LiveGrants::session`]), a route that ends a grant calls [`LiveGrants::end`] once the table says so, and the socket's
//! look ([`LiveGrants::is_current`]) costs no I/O. The reference is named after the grant (`grant:<id>`), so it can never be
//! the name of a sign-in session (the SHA-256 of a cookie, 64 hexadecimal digits).
//!
//! It is a hint made fast and not the authority: the table is. A grant that is not in the index (the process restarted,
//! the index was full) is not current, so the socket ends and the client connects again, and the next call reads the
//! table. The index assumes one server process, as the session index does.

use crate::{RevocationBus, Revoked, SessionRef};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most grants the index holds. A person has at most 20 live grants and a server a few dozen people, so a server that
/// reaches this is not well: one more is not admitted, and the call is `unavailable`.
pub const MAX_LIVE_GRANTS: usize = 4096;

const PREFIX: &str = "grant:";

/// Why [`LiveGrants::admit`] did not admit a grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAdmitted {
    /// The grant was ended after the call began (a revoke landed while the table was being read): refuse the call as a
    /// revoked grant, the table says so now.
    Ended,
    /// The bus lost track of what was ended meanwhile, or the index is full: the call cannot be decided now, ask again.
    Unavailable,
}

/// See the module documentation.
#[derive(Debug)]
pub struct LiveGrants {
    bus: Arc<RevocationBus>,
    live: Mutex<HashSet<String>>,
}

impl LiveGrants {
    /// An index that announces the end of a grant on `bus`. Give it the bus the server's authenticator exposes
    /// ([`crate::Authenticator::revocations`]), which is the one sockets read.
    pub fn new(bus: Arc<RevocationBus>) -> Self {
        LiveGrants {
            bus,
            live: Mutex::default(),
        }
    }

    fn live(&self) -> MutexGuard<'_, HashSet<String>> {
        // Nothing here leaves a half made entry: a panic elsewhere while it was held is no reason to refuse everyone.
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The reference of the grant `id` (`gr_...`): what the identity of an agent's token carries and what the bus names.
    pub fn session(id: &str) -> SessionRef {
        SessionRef::new(format!("{PREFIX}{id}"))
    }

    /// Whether `session` names a grant (and so is for this index to answer, not for the sign-in sessions).
    pub fn owns(session: &SessionRef) -> bool {
        session.as_str().starts_with(PREFIX)
    }

    /// The bus the end of a grant is announced on.
    pub fn bus(&self) -> &Arc<RevocationBus> {
        &self.bus
    }

    /// The epoch of the bus: read it **before** the table is asked, and give it to [`LiveGrants::admit`].
    pub fn epoch(&self) -> u64 {
        self.bus.epoch()
    }

    /// Admit grant `id` that the table said was active, after the bus had the epoch `epoch` when the question began. A
    /// grant that was ended since is [`NotAdmitted::Ended`]: both steps are under the lock that [`LiveGrants::end`] takes,
    /// so a call that was waiting for the table when the grant ended either is refused here or is removed by the end.
    pub fn admit(&self, id: &str, epoch: u64) -> Result<SessionRef, NotAdmitted> {
        let session = Self::session(id);
        let mut live = self.live();
        match self.bus.since(epoch, &session) {
            Revoked::No => {}
            Revoked::Yes => return Err(NotAdmitted::Ended),
            Revoked::Unknown => return Err(NotAdmitted::Unavailable),
        }
        if !live.contains(session.as_str()) && live.len() >= MAX_LIVE_GRANTS {
            return Err(NotAdmitted::Unavailable);
        }
        live.insert(session.as_str().to_owned());
        Ok(session)
    }

    /// End grant `id` for every later look: it leaves the index and its reference goes on the bus, which its open sockets
    /// read. The caller has ended it in the table first, because a table that still says active would admit the next token
    /// again. Safe to call for a grant that is not in the index, and twice.
    pub fn end(&self, id: &str) {
        let session = Self::session(id);
        let mut live = self.live();
        live.remove(session.as_str());
        self.bus.publish(session);
    }

    /// Whether `session` names a grant that is in the index. A reference that is not a grant's is never current here.
    pub fn is_current(&self, session: &SessionRef) -> bool {
        Self::owns(session) && self.live().contains(session.as_str())
    }
}
