//! The kind of client a credential belongs to (U12), and the set of kinds a server accepts.
//!
//! The kind is a property of the credential the server holds (a development token today, an OAuth client
//! registration or a cookie later). It is never read from a header, a query, a body or a user agent.

use std::fmt;

/// Web, desktop or agent: how an actor connects, not who the actor is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientKind {
    Web,
    Desktop,
    Agent,
}

impl ClientKind {
    /// Every kind, in the order the settings list them.
    pub const ALL: [ClientKind; 3] = [ClientKind::Web, ClientKind::Desktop, ClientKind::Agent];

    /// The lower-case name used in settings, in `whoami` and in a refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            ClientKind::Web => "web",
            ClientKind::Desktop => "desktop",
            ClientKind::Agent => "agent",
        }
    }

    /// The kind named `name` (exact, lower case), or `None`.
    pub fn parse(name: &str) -> Option<ClientKind> {
        ClientKind::ALL.into_iter().find(|k| k.as_str() == name)
    }

    /// The place of the kind in [`ClientKind::ALL`].
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

impl fmt::Display for ClientKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The kinds a server accepts. The default accepts all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedKinds(u8);

impl Default for AcceptedKinds {
    fn default() -> Self {
        AcceptedKinds::all()
    }
}

impl AcceptedKinds {
    /// Every kind.
    pub fn all() -> Self {
        AcceptedKinds(ClientKind::ALL.iter().fold(0, |m, k| m | k.bit()))
    }

    /// A comma separated list of kind names (`web,desktop`), spaces around a name ignored. An empty list, an empty
    /// entry and an unknown name are errors, because a typo must not lock everybody out or let a kind in.
    pub fn parse(list: &str) -> Result<Self, String> {
        let mut mask = 0;
        for name in list.split(',').map(str::trim) {
            match ClientKind::parse(name) {
                Some(k) => mask |= k.bit(),
                None => {
                    return Err(format!(
                        "{name:?} is not a client kind; the kinds are web, desktop and agent, comma separated"
                    ));
                }
            }
        }
        Ok(AcceptedKinds(mask))
    }

    /// True when `kind` is accepted.
    pub fn accepts(self, kind: ClientKind) -> bool {
        self.0 & kind.bit() != 0
    }

    /// The accepted names, comma separated, for a message.
    pub fn names(self) -> String {
        let list: Vec<&str> = ClientKind::ALL
            .into_iter()
            .filter(|k| self.accepts(*k))
            .map(ClientKind::as_str)
            .collect();
        list.join(", ")
    }
}
