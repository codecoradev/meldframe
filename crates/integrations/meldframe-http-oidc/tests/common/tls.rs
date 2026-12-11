//! A throwaway certificate authority and the leaf certificates it signs, for a stub provider that speaks TLS.
//!
//! Nothing here secures anything: the authority is made for one test, signs a few certificates and is dropped with it.
//! The client under test is told to trust the authority's certificate (`Settings::trust_root_der`), which is the one
//! way a test can make a chain good without a name that a public authority signed.

use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, DnType, IsCa, KeyPair, KeyUsagePurpose,
    date_time_ymd,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::sync::Arc;
use tokio_rustls::TlsAcceptor;

/// When a leaf certificate is valid.
#[derive(Clone, Copy)]
pub enum Validity {
    /// From 2020 to 2999.
    Good,
    /// From 2019 to 2021: over.
    Expired,
    /// From 2998 to 2999: not yet.
    NotYet,
}

pub struct Pki {
    issuer: CertifiedIssuer<'static, KeyPair>,
}

/// A certificate chain and its private key, ready for a server.
pub struct Identity {
    chain: Vec<CertificateDer<'static>>,
    key: Vec<u8>,
}

impl Pki {
    pub fn new(name: &str) -> Pki {
        let mut params = CertificateParams::new(Vec::new()).expect("params");
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        params.distinguished_name.push(DnType::CommonName, name);
        let key = KeyPair::generate().expect("a key");
        Pki {
            issuer: CertifiedIssuer::self_signed(params, key).expect("a self-signed authority"),
        }
    }

    /// The certificate of the authority, which a client is told to trust.
    pub fn root_der(&self) -> Vec<u8> {
        self.issuer.der().as_ref().to_vec()
    }

    /// A leaf certificate for `names`, signed by this authority.
    pub fn leaf(&self, names: &[&str], validity: Validity) -> Identity {
        let mut params =
            CertificateParams::new(names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>())
                .expect("params");
        params
            .distinguished_name
            .push(DnType::CommonName, names.first().copied().unwrap_or("leaf"));
        let (from, to) = match validity {
            Validity::Good => (date_time_ymd(2020, 1, 1), date_time_ymd(2999, 1, 1)),
            Validity::Expired => (date_time_ymd(2019, 1, 1), date_time_ymd(2021, 1, 1)),
            Validity::NotYet => (date_time_ymd(2998, 1, 1), date_time_ymd(2999, 1, 1)),
        };
        params.not_before = from;
        params.not_after = to;
        let key = KeyPair::generate().expect("a key");
        let cert = params.signed_by(&key, &self.issuer).expect("a leaf");
        Identity {
            chain: vec![cert.der().clone()],
            key: key.serialize_der(),
        }
    }
}

/// A certificate that signs itself (nobody vouches for it), for `names`.
pub fn self_signed(names: &[&str]) -> Identity {
    let params = CertificateParams::new(names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>())
        .expect("params");
    let key = KeyPair::generate().expect("a key");
    let cert = params.self_signed(&key).expect("a certificate");
    Identity {
        chain: vec![cert.der().clone()],
        key: key.serialize_der(),
    }
}

impl Identity {
    pub fn acceptor(&self) -> TlsAcceptor {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone()));
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("protocol versions")
            .with_no_client_auth()
            .with_single_cert(self.chain.clone(), key)
            .expect("a usable certificate and key");
        TlsAcceptor::from(Arc::new(config))
    }
}
