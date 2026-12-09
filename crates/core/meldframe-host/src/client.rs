//! The set of client kinds a server accepts (U12).
//!
//! [`ClientKind`] is in `meldframe-principal`, because a principal carries it.
//!
//! The kind is a property of the credential the server holds (a development token today, an OAuth client
//! registration or a cookie later). It is never read from a header, a query, a body or a user agent.

use crate::ClientKind;

fn bit(kind: ClientKind) -> u8 {
    1 << (kind as u8)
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
        AcceptedKinds(ClientKind::ALL.iter().fold(0, |m, k| m | bit(*k)))
    }

    /// A comma separated list of kind names (`web,desktop`), spaces around a name ignored. An empty list, an empty
    /// entry and an unknown name are errors, because a typo must not lock everybody out or let a kind in.
    pub fn parse(list: &str) -> Result<Self, String> {
        let mut mask = 0;
        for name in list.split(',').map(str::trim) {
            match ClientKind::parse(name) {
                Some(k) => mask |= bit(k),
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
        self.0 & bit(kind) != 0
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
