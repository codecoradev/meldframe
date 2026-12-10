//! The client: discovery, the key set, the authorization URL and the code exchange, over one bounded HTTP client and two
//! caches.
//!
//! It holds no session, sets no cookie and answers no route: it is what the sign-in routes of slice 11b and the agent
//! resolver of slice 15b call. One value is cheap to clone and is meant to be shared.

use crate::cache::Cache;
use crate::clock::Clock;
use crate::discovery::Discovery;
use crate::error::{Cause, DocumentProblem, Endpoint, OidcError};
use crate::exchange;
use crate::fetch::Fetcher;
use crate::keys::kid_hint;
use crate::settings::{Settings, SettingsError};
use crate::target::Target;
use meldframe_oidc::{
    Attempt, AuthorizeRequest, IdTokenRules, Jwks, Lookup, Redeemed, authorize_url, verify_id_token,
};
use std::fmt;
use std::sync::Arc;

/// The scope of a web sign-in (ADR-0022: `openid profile`, no `offline_access`).
const SIGN_IN_SCOPE: &[&str] = &["openid", "profile"];
const DISCOVERY_PATH: &str = "/.well-known/openid-configuration";
/// Where the grant revoke is, under the issuer's ORIGIN and not under the issuer's path: Gatehouse mounts its internal
/// routes at the root of its host, apart from the `/api/auth` of the issuer (`src/routes/internal-oauth.ts`), and the
/// discovery document does not name it.
pub(crate) const REVOKE_PATH: &str = "/api/internal/oauth/grants/revoke";
const KEY_SET_TYPES: &[&str] = &["application/json", "application/jwk-set+json"];
const JSON: &[&str] = &["application/json"];

/// A person the provider signed in: what the ID token says, after every rule of `meldframe-oidc` held.
///
/// `name` is the sender's text and is not cleaned: a caller makes it safe where it enters the app layer (rule U9). No
/// token of the provider is kept anywhere: the access token is dropped unread and the ID token is not part of this.
pub struct SignedIn {
    subject: String,
    sid: Option<String>,
    name: Option<String>,
}

impl SignedIn {
    /// The subject, a non-empty string of at most 255 bytes.
    pub fn subject(&self) -> &str {
        &self.subject
    }
    /// The provider's session id, when the ID token has one.
    pub fn sid(&self) -> Option<&str> {
        self.sid.as_deref()
    }
    /// The `name` claim when it is a string. Not cleaned, not capped.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

impl fmt::Debug for SignedIn {
    /// Which parts are there and nothing of what they say: a subject is personal data.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignedIn")
            .field("sid", &self.sid.is_some())
            .field("name", &self.name.is_some())
            .finish_non_exhaustive()
    }
}

pub(crate) struct Inner {
    pub(crate) settings: Settings,
    discovery_target: Target,
    pub(crate) revoke_target: Target,
    pub(crate) fetcher: Fetcher,
    clock: Arc<dyn Clock>,
    discovery: Cache<Discovery>,
    keys: Cache<Jwks>,
}

/// The OIDC client of the server. Clone it to share it.
#[derive(Clone)]
pub struct OidcClient(pub(crate) Arc<Inner>);

impl fmt::Debug for OidcClient {
    /// The settings (whose secret is redacted) and nothing of what is cached.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OidcClient")
            .field("settings", &self.0.settings)
            .finish_non_exhaustive()
    }
}

impl OidcClient {
    /// A client for `settings`, reading time from `clock`. Nothing is fetched until it is needed.
    pub fn new(settings: Settings, clock: Arc<dyn Clock>) -> Result<OidcClient, SettingsError> {
        let fetcher = Fetcher::new(&settings).ok_or(SettingsError::HttpClient)?;
        let discovery = format!("{}{DISCOVERY_PATH}", settings.issuer.trim_end_matches('/'));
        let discovery_target = Target::parse(&discovery).map_err(|_| SettingsError::Issuer)?;
        let issuer_target = Target::parse(&settings.issuer).map_err(|_| SettingsError::Issuer)?;
        let revoke = format!("{}{}", issuer_target.origin(), REVOKE_PATH);
        let revoke_target = Target::parse(&revoke).map_err(|_| SettingsError::Issuer)?;
        Ok(OidcClient(Arc::new(Inner {
            settings,
            discovery_target,
            revoke_target,
            fetcher,
            clock,
            discovery: Cache::new(),
            keys: Cache::new(),
        })))
    }

    pub fn settings(&self) -> &Settings {
        &self.0.settings
    }

    /// How many requests the client has sent to the provider, whatever came of them. A cache hit sends none.
    pub fn requests_made(&self) -> u64 {
        self.0.fetcher.requests()
    }

    /// The endpoints of the provider, from the cache or fetched (see the rules of the cache).
    pub async fn discovery(&self) -> Result<Arc<Discovery>, OidcError> {
        let this = &self.0;
        this.discovery
            .get(&*this.clock, |_| true, || self.fetch_discovery())
            .await
    }

    async fn fetch_discovery(&self) -> Result<Discovery, OidcError> {
        let this = &self.0;
        let reply = this
            .fetcher
            .get(&this.discovery_target)
            .await
            .map_err(OidcError::Unavailable)?;
        expect_ok(reply.status)?;
        let document = reply.object(JSON).map_err(OidcError::Unavailable)?;
        Discovery::parse(&document, &this.settings)
    }

    /// The URL the browser is sent to for `attempt`: the provider's authorization endpoint, our client id and
    /// redirect address, `openid profile`, and the attempt's state, nonce and S256 challenge.
    pub async fn authorization_url(&self, attempt: &Attempt) -> Result<String, OidcError> {
        let discovery = self.discovery().await?;
        let request = AuthorizeRequest {
            endpoint: discovery.authorization_endpoint(),
            client_id: &self.0.settings.client_id,
            redirect_uri: &self.0.settings.redirect_uri,
            scope: SIGN_IN_SCOPE,
        };
        authorize_url(&request, attempt).map_err(|_| {
            OidcError::Document(DocumentProblem::DiscoveryEndpoint(Endpoint::Authorization))
        })
    }

    /// The key set to judge `token` with: the one held, or a new one when the token names a key the held set does not
    /// have (see the rules of the cache). A token that names a key that is not in the set that was just fetched gets
    /// that set, and the verification refuses it as an unknown key; a token that names a key the client may not yet
    /// have seen, inside the minute after a fetch, is `Unavailable`.
    pub async fn keys_for_token(&self, token: &str) -> Result<Arc<Jwks>, OidcError> {
        self.keys(kid_hint(token).as_deref()).await
    }

    /// The key set, with the key `kid` in it when one is asked for.
    pub async fn keys(&self, kid: Option<&str>) -> Result<Arc<Jwks>, OidcError> {
        let this = &self.0;
        let has_answer = |jwks: &Jwks| kid.is_none_or(|k| !matches!(jwks.get(k), Lookup::Unknown));
        this.keys
            .get(&*this.clock, has_answer, || self.fetch_keys())
            .await
    }

    async fn fetch_keys(&self) -> Result<Jwks, OidcError> {
        let discovery = self.discovery().await?;
        let reply = self
            .0
            .fetcher
            .get(discovery.jwks_target())
            .await
            .map_err(OidcError::Unavailable)?;
        expect_ok(reply.status)?;
        if !reply.is(KEY_SET_TYPES) {
            return Err(OidcError::Unavailable(Cause::ContentType));
        }
        let keys = Jwks::parse(&reply.body)
            .map_err(|e| OidcError::Document(DocumentProblem::KeySet(e)))?;
        if keys.usable() == 0 {
            return Err(OidcError::Document(DocumentProblem::KeySetEmpty));
        }
        Ok(keys)
    }

    /// Exchanges the `code` of a callback that `redeemed` proved, with the attempt's PKCE verifier, and judges the ID
    /// token it returns against the attempt's nonce, the issuer, this client's id and the key set (the rules of
    /// `meldframe_oidc::verify_id_token`). The code is checked for its shape before any call. The code is spent at the
    /// provider by the exchange: an outage after it fails the sign-in, and the person starts a new one.
    pub async fn sign_in(&self, code: &str, redeemed: &Redeemed) -> Result<SignedIn, OidcError> {
        if !exchange::plain_code(code) {
            return Err(OidcError::Exchange(
                crate::error::ExchangeProblem::CodeInvalid,
            ));
        }
        let this = &self.0;
        let discovery = self.discovery().await?;
        let request = exchange::request(
            &this.settings,
            discovery.client_auth(),
            code,
            redeemed.verifier(),
        );
        let reply = this
            .fetcher
            .post_form(
                discovery.token_target(),
                request.authorization,
                request.body,
            )
            .await
            .map_err(OidcError::Unavailable)?;
        let id_token = exchange::read(&reply)?;
        let keys = self.keys_for_token(&id_token).await?;
        let rules = IdTokenRules::new(
            &this.settings.issuer,
            &this.settings.client_id,
            this.clock.now(),
            this.settings.id_token_lifetime_secs,
        )
        .expect("the settings hold an issuer and a client id");
        let token =
            verify_id_token(&id_token, &keys, redeemed, &rules).map_err(OidcError::Token)?;
        Ok(SignedIn {
            subject: token.subject().to_owned(),
            sid: token.sid().map(str::to_owned),
            name: token.claims().str("name").map(str::to_owned),
        })
    }
}

/// `200` is the one status of a document: any other is an outage (a `5xx`) or a provider that is not where it was.
fn expect_ok(status: u16) -> Result<(), OidcError> {
    match status {
        200 => Ok(()),
        500..=599 => Err(OidcError::Unavailable(Cause::Server)),
        _ => Err(OidcError::Unavailable(Cause::Status)),
    }
}
