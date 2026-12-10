//! Why the HTTP client could not be made, told so that an operator can act on it.
//!
//! On Linux the TLS stack reads the system's CA certificates when the client is made, and a host that has none (a
//! minimal container image without `ca-certificates`) makes `reqwest` fail with a builder error whose source chain ends
//! in a `rustls::Error::General` that says so. Without this the server would stop at start with only "the HTTP client
//! could not be made". The match is on the words of that one message, which belong to a dependency: if they change the
//! error falls back to the general one, and `tests/tls_trust_store.rs` (a real client with no store) fails.

use crate::settings::SettingsError;
use std::error::Error;

/// The words `rustls-platform-verifier` gives when the system has no CA certificate it could read.
const NO_STORE: &str = "No CA certificates were loaded";

/// The setting error for a failed client build: `NoCaCertificates` when some link of the chain says there was no CA
/// store, `HttpClient` for anything else.
pub(crate) fn of(error: &(dyn Error + 'static)) -> SettingsError {
    let mut link: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(e) = link {
        if let Some(rustls::Error::General(words)) = e.downcast_ref::<rustls::Error>()
            && words.contains(NO_STORE)
        {
            return SettingsError::NoCaCertificates;
        }
        link = e.source();
    }
    SettingsError::HttpClient
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt;

    /// An error with a source, as `reqwest`'s builder error is.
    #[derive(Debug)]
    struct Wrapped(Box<dyn Error + 'static>);

    impl fmt::Display for Wrapped {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("builder error")
        }
    }

    impl Error for Wrapped {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            Some(self.0.as_ref())
        }
    }

    fn general(words: &str) -> Wrapped {
        Wrapped(Box::new(rustls::Error::General(words.to_owned())))
    }

    #[test]
    fn a_chain_that_ends_in_no_ca_certificates_is_told_so() {
        let e = general("No CA certificates were loaded from the system");
        assert_eq!(of(&e), SettingsError::NoCaCertificates);
        // However deep it sits, and bare.
        let deeper = Wrapped(Box::new(e));
        assert_eq!(of(&deeper), SettingsError::NoCaCertificates);
        let bare = rustls::Error::General("No CA certificates were loaded from the system".into());
        assert_eq!(of(&bare), SettingsError::NoCaCertificates);
    }

    #[test]
    fn every_other_failure_stays_the_general_one() {
        assert_eq!(
            of(&general("some other general failure")),
            SettingsError::HttpClient
        );
        assert_eq!(
            of(&Wrapped(Box::new(rustls::Error::HandshakeNotComplete))),
            SettingsError::HttpClient
        );
        assert_eq!(
            of(&Wrapped(Box::new(fmt::Error))),
            SettingsError::HttpClient
        );
    }
}
